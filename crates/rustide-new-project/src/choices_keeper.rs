//! The [`ChoicesKeeper`] type.

use std::{collections::VecDeque, mem, path::PathBuf, time::Duration};

use async_channel::{Receiver, Sender};
use gpui::{App, AppContext as _, AsyncApp, Entity, Task};
use rustide_workspace::{ProjectChoices, ProjectChoicesFile};

use crate::{
    project_creations::ProjectCreations,
    remembered_creations::{NotedCreation, RememberedCreations},
};

/// How long Rustide waits for the choices to be written when it exits.
pub(crate) const WRITING_PATIENCE: Duration = Duration::from_secs(2);

/// Keeps what the next dialog begins with in a file (NEWPROJ-113). One task on the background executor does everything with the file, in the order it is told
/// to. Each creation counts at once, and again on top of what other Rustides wrote meanwhile, as soon as it is in the file.
#[derive(Debug)]
pub(crate) struct ChoicesKeeper {
    /// The creations that are not in the file yet, in their order.
    unwritten: VecDeque<NotedCreation>,
    /// What reads and writes the file, and what takes over the result. They come before `orders`, so that they are dropped before the channel closes.
    _tasks: [Task<()>; 2],
    /// Where writes are ordered.
    orders: Sender<FileOrder>,
}

impl ChoicesKeeper {
    /// Begins to read the file in `folder` in the background, for `creations`, which get everything that was read.
    pub(crate) fn start(folder: PathBuf, creations: &Entity<ProjectCreations>, app: &App) -> Self {
        let (orders, ordered) = async_channel::unbounded();
        let (results, done) = async_channel::unbounded();
        let file_task = app.background_spawn(keep_file(ProjectChoicesFile::new(folder), ordered, results));
        let taker = creations.downgrade();
        let result_task = app.spawn(async move |task_app: &mut AsyncApp| {
            while let Ok(result) = done.recv().await {
                if taker.update(task_app, |this, context| this.take_choices(result, context)).is_err() {
                    return;
                }
            }
        });
        Self { unwritten: VecDeque::new(), _tasks: [file_task, result_task], orders }
    }

    /// Has `creation` written.
    pub(crate) fn note(&mut self, creation: NotedCreation) {
        match self.orders.try_send(FileOrder::Note(Box::new(creation.clone()))) {
            Ok(()) => self.unwritten.push_back(creation),
            Err(error) => tracing::warn!(%error, "the choices for new projects are not written any more"),
        }
    }

    /// Returns what is remembered after `result`, with the creations that are not in the file yet on top, or `None` when the file could not be used.
    pub(crate) fn take(&mut self, result: FileResult) -> Option<RememberedCreations> {
        self.unwritten.drain(..result.written_count.min(self.unwritten.len()));
        let mut remembered = RememberedCreations::of(result.choices?);
        for creation in &self.unwritten {
            remembered.note(creation);
        }
        Some(remembered)
    }

    /// Returns what ends when every creation so far was written.
    pub(crate) fn finish(&self, app: &App) -> Task<Result<(), String>> {
        let (done, written) = async_channel::bounded(1);
        let orders = self.orders.clone();
        app.background_spawn(async move {
            let stopped = || "the choices for new projects are not written any more".to_owned();
            orders.send(FileOrder::Tell(done)).await.map_err(|_| stopped())?;
            written.recv().await.map_err(|_| stopped())
        })
    }
}

/// What the task with the file is told to do.
#[derive(Debug)]
enum FileOrder {
    /// Take over this creation in the file.
    Note(Box<NotedCreation>),
    /// Say when everything before this is done.
    Tell(Sender<()>),
}

/// What came of reading the file or of writing a creation into it.
#[derive(Debug)]
pub(crate) struct FileResult {
    /// How many creations were written, the ones noted first.
    written_count: usize,
    /// What the file holds now, or `None` when that failed.
    choices: Option<ProjectChoices>,
}

/// Reads `file`, then does what is `ordered`, and tells what came of each in `results`. A creation that could not be written is written with the next one.
async fn keep_file(file: ProjectChoicesFile, ordered: Receiver<FileOrder>, results: Sender<FileResult>) {
    let mut unwritten: Vec<NotedCreation> = Vec::new();
    let mut outcome = Some((0, file.read()));
    loop {
        if let Some((written_count, read)) = outcome.take() {
            let choices = read.inspect_err(|error| tracing::warn!(%error, "the choices for new projects are not up to date")).ok();
            if results.send(FileResult { written_count, choices }).await.is_err() {
                return;
            }
        }
        let Ok(order) = ordered.recv().await else { return };
        match order {
            FileOrder::Note(creation) => {
                unwritten.push(*creation);
                let written = file.change(|choices| {
                    let mut remembered = RememberedCreations::of(choices.clone());
                    for noted in &unwritten {
                        remembered.note(noted);
                    }
                    *choices = remembered.to_choices();
                });
                let written_count = if written.is_ok() { mem::take(&mut unwritten).len() } else { 0 };
                outcome = Some((written_count, written));
            }
            FileOrder::Tell(done) => {
                if done.send(()).await.is_err() {
                    tracing::debug!("nobody waits for the choices for new projects any more");
                }
            }
        }
    }
}
