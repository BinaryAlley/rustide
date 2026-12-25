//! Finds out which of the documents that are to come back still have their file (SOLSTATE-023, SOLSTATE-033).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::Duration,
};

use async_channel::Receiver;
use gpui::{App, AppContext as _, Task};
use rustide_platform::PathDestination;
use rustide_workspace::{FilePresence, RememberedDocument, SolutionStateFolder};

/// How long the files outside the solution's folder are waited for (SOLSTATE-033).
const PATIENCE: Duration = Duration::from_secs(1);

/// A document that is to come back, with what is known about its file.
#[derive(Debug)]
pub(crate) struct FoundDocument {
    /// The document.
    pub(crate) document: RememberedDocument,
    /// Whether its file is there.
    pub(crate) presence: FilePresence,
    /// Where the path of a file that is gone leads, which decides who is told that it is gone; `None` for every other file.
    pub(crate) destination: Option<PathDestination>,
}

/// Looks in the background for the files of `documents`, and returns with each whether it is there. The files inside the solution's folder, which was just
/// read, are looked at one after the other. The others can be on a drive that does not answer: each drive is asked by itself, and only for a time.
pub(crate) fn find_files(documents: Vec<RememberedDocument>, folder: &SolutionStateFolder, app: &App) -> Task<Vec<FoundDocument>> {
    let mut inside = Vec::new();
    let mut outside: HashMap<Option<PathBuf>, Vec<(usize, PathBuf)>> = HashMap::new();
    for (index, document) in documents.iter().enumerate() {
        let wanted = (index, document.path.clone());
        if folder.is_beside(&document.path) {
            inside.push(wanted);
        } else {
            outside.entry(document.path.ancestors().last().map(Path::to_path_buf)).or_default().push(wanted);
        }
    }
    let (answers, answered) = async_channel::unbounded();
    for wanted in outside.into_values() {
        let told = answers.clone();
        // It goes on until the drive answers, however long that takes, and then finds that nobody listens any more.
        app.background_spawn(async move {
            for (index, path) in wanted {
                if told.try_send((index, look_for(&path))).is_err() {
                    return;
                }
            }
        })
        .detach();
    }
    drop(answers);
    let others = answers_in_time(answered, app);
    let own = app.background_spawn(async move { inside.into_iter().map(|(index, path)| (index, look_for(&path))).collect::<Vec<_>>() });
    app.background_spawn(async move {
        let mut known: HashMap<usize, (FilePresence, Option<PathDestination>)> = own.await.into_iter().chain(others.await).collect();
        let with_file = |(index, document): (usize, RememberedDocument)| {
            let (presence, destination) = known.remove(&index).unwrap_or((FilePresence::Unreachable, None));
            FoundDocument { document, presence, destination }
        };
        documents.into_iter().enumerate().map(with_file).collect()
    })
}

/// Returns whether the file at `path` is there and, when it is gone, where the path leads. This asks the disk.
fn look_for(path: &Path) -> (FilePresence, Option<PathDestination>) {
    let presence = FilePresence::of(path);
    (presence, (presence == FilePresence::Gone).then(|| PathDestination::of(path)))
}

/// Returns what comes from `answered` until nothing more can come or the time is over.
fn answers_in_time<T: Send + 'static>(answered: Receiver<T>, app: &App) -> Task<Vec<T>> {
    let (executor, waiting) = (app.background_executor().clone(), answered.clone());
    let limit = app.background_spawn(async move {
        executor.timer(PATIENCE).await;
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
