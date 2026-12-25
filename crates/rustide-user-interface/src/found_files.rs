//! Finds out which of the documents that are to come back still have their file (SOLSTATE-023, SOLSTATE-033).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::Duration,
};

use async_channel::Receiver;
#[cfg(any(test, feature = "fixtures"))]
use gpui::Global;
use gpui::{App, AppContext as _, Task};
use rustide_platform::PathDestination;
use rustide_workspace::{FilePresence, RememberedDocument, SolutionStateFolder};

use crate::document_editors::editor_for;

/// How long the files outside the solution's folder are waited for (SOLSTATE-033).
const PATIENCE: Duration = Duration::from_secs(1);

/// A document that is to come back, with what is known about its file.
#[derive(Debug)]
pub(crate) struct FoundDocument {
    /// The document.
    pub(crate) document: RememberedDocument,
    /// Whether its file is there.
    pub(crate) presence: FilePresence,
    /// Where the path leads of a file that is gone, or that no editor shows any more. That decides who is told that it did not come back. `None` for every
    /// other file.
    pub(crate) destination: Option<PathDestination>,
}

/// A file to look for.
#[derive(Debug)]
struct WantedFile {
    /// Its path.
    path: PathBuf,
    /// Whether there is an editor that shows such a file.
    has_editor: bool,
}

/// Looks in the background for the files of `documents`, and returns with each whether it is there. The files inside the solution's folder, which was just
/// read, are looked at one after the other. The others can be on a drive that does not answer: each drive is asked by itself, and only for a time.
pub(crate) fn find_files(documents: Vec<RememberedDocument>, folder: &SolutionStateFolder, app: &App) -> Task<Vec<FoundDocument>> {
    let wanted_of = |document: &RememberedDocument| WantedFile { path: document.path.clone(), has_editor: editor_for(app, &document.path).is_some() };
    let (inside, outside): (Vec<_>, Vec<_>) = documents.iter().map(wanted_of).enumerate().partition(|(_, file)| folder.is_beside(&file.path));
    let wanted = outside.into_iter().map(|(index, file)| (file.path.clone(), (index, file))).collect();
    let others = answers_in_time(ask_drives(wanted, |(index, file)| (index, look_for(&file)), app), app);
    let own = app.background_spawn(async move { inside.into_iter().map(|(index, file)| (index, look_for(&file))).collect::<Vec<_>>() });
    app.background_spawn(async move {
        let mut known: HashMap<usize, (FilePresence, Option<PathDestination>)> = own.await.into_iter().chain(others.await).collect();
        let with_file = |(index, document): (usize, RememberedDocument)| {
            let (presence, destination) = known.remove(&index).unwrap_or((FilePresence::Unreachable, None));
            FoundDocument { document, presence, destination }
        };
        documents.into_iter().enumerate().map(with_file).collect()
    })
}

/// Lets `look` do something in the background with each of `wanted`, which is about the file at the path with it, and returns where what comes of it arrives.
/// Each drive is asked by itself, one file after the other, so one that does not answer holds up only its own files. When nobody listens any more, no further
/// file is looked at.
pub(crate) fn ask_drives<W, T>(wanted: Vec<(PathBuf, W)>, look: impl Fn(W) -> T + Copy + Send + 'static, app: &App) -> Receiver<T>
where
    W: Send + 'static,
    T: Send + 'static,
{
    let mut drives: HashMap<Drive, Vec<W>> = HashMap::new();
    for (path, about) in wanted {
        drives.entry(Drive::of(&path, app)).or_default().push(about);
    }
    let (answers, answered) = async_channel::unbounded();
    for (drive, asked) in drives {
        let (told, silence) = (answers.clone(), app.background_executor().clone());
        // It goes on until the drive answers, however long that takes, and then finds that nobody listens any more.
        app.background_spawn(async move {
            if drive.is_silent {
                // A future that nothing can wake up would be dropped, and nobody would wait for this drive any more.
                silence.timer(SILENCE).await;
            }
            for about in asked {
                if told.try_send(look(about)).is_err() {
                    return;
                }
            }
        })
        .detach();
    }
    answered
}

/// How long a drive says nothing that stands in for one that never answers.
const SILENCE: Duration = Duration::from_hours(24 * 365);

/// What answers, or does not, for all files on it.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct Drive {
    /// Its root, or `None` for a path without one.
    root: Option<PathBuf>,
    /// Whether it stands in for one that never answers, in a test.
    is_silent: bool,
}

impl Drive {
    /// Returns the drive that the file at `path` is on.
    #[cfg_attr(not(any(test, feature = "fixtures")), expect(unused_variables, reason = "only tests have drives that never answer"))]
    fn of(path: &Path, app: &App) -> Self {
        #[cfg(any(test, feature = "fixtures"))]
        if let Some(silent) = app.try_global::<SilentDrive>().filter(|silent| path.starts_with(&silent.0)) {
            return Self { root: Some(silent.0.clone()), is_silent: true };
        }
        Self { root: path.ancestors().last().map(Path::to_path_buf), is_silent: false }
    }
}

/// The folder that is on a drive which never answers, in a test.
#[cfg(any(test, feature = "fixtures"))]
#[derive(Debug)]
struct SilentDrive(PathBuf);

#[cfg(any(test, feature = "fixtures"))]
impl Global for SilentDrive {}

/// Makes `folder` stand in for a drive that never answers when somebody asks how files are on it. This is for tests only.
#[cfg(any(test, feature = "fixtures"))]
pub fn silence_drive(app: &mut App, folder: impl Into<PathBuf>) {
    app.set_global(SilentDrive(folder.into()));
}

/// Returns whether `file` is there and, when it is gone or nothing shows it any more, where its path leads. This asks the disk.
fn look_for(file: &WantedFile) -> (FilePresence, Option<PathDestination>) {
    let presence = FilePresence::of(&file.path);
    let is_lost = match presence {
        FilePresence::Present => !file.has_editor,
        FilePresence::Gone => true,
        FilePresence::Unreachable => false,
    };
    (presence, is_lost.then(|| PathDestination::of(&file.path)))
}

/// Returns what comes from `answered` until nothing more can come or the time is over.
fn answers_in_time<T: Send + 'static>(answered: Receiver<T>, app: &App) -> Task<Vec<T>> {
    answers_within(PATIENCE, answered, app)
}

/// Returns what comes from `answered` until nothing more can come or `patience` is over.
pub(crate) fn answers_within<T: Send + 'static>(patience: Duration, answered: Receiver<T>, app: &App) -> Task<Vec<T>> {
    let (executor, waiting) = (app.background_executor().clone(), answered.clone());
    let limit = app.background_spawn(async move {
        executor.timer(patience).await;
        waiting.close();
    });
    app.background_spawn(async move {
        let mut answers = Vec::new();
        while let Ok(answer) = answered.recv().await {
            answers.push(answer);
        }
        drop(limit);
        answers
    })
}

#[cfg(test)]
#[path = "../tests/unit/found_files.rs"]
mod tests;
