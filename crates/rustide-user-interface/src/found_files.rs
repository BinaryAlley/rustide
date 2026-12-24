//! Finds out which of the documents that are to come back still have their file (SOLSTATE-023, SOLSTATE-033).

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    time::Duration,
};

use async_channel::Receiver;
use gpui::{App, AppContext as _, Task};
use rustide_workspace::{FilePresence, RememberedDocument, SolutionStateFolder};

/// How long the files outside the solution's folder are waited for (SOLSTATE-033).
const PATIENCE: Duration = Duration::from_secs(1);

/// Looks in the background for the files of `documents`, and returns with each whether it is there. The files inside the solution's folder, which was just
/// read, are looked at one after the other. The others can be on a drive that does not answer: each drive is asked by itself, and only for a time.
pub(crate) fn find_files(documents: Vec<RememberedDocument>, folder: &SolutionStateFolder, app: &App) -> Task<Vec<(RememberedDocument, FilePresence)>> {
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
                if told.try_send((index, FilePresence::of(&path))).is_err() {
                    return;
                }
            }
        })
        .detach();
    }
    drop(answers);
    let others = answers_in_time(answered, app);
    let own = app.background_spawn(async move { inside.into_iter().map(|(index, path)| (index, FilePresence::of(&path))).collect::<Vec<_>>() });
    app.background_spawn(async move {
        let known: HashMap<usize, FilePresence> = own.await.into_iter().chain(others.await).collect();
        let presence = |index: usize| known.get(&index).copied().unwrap_or(FilePresence::Unreachable);
        documents.into_iter().enumerate().map(|(index, document)| (document, presence(index))).collect()
    })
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
