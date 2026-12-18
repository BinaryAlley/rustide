//! The [`WaitingChanges`] type.

use std::{collections::HashMap, mem, path::PathBuf};

use crate::FolderWatchEvent;

/// The changes that were reported and not read yet, with a limit on how many there can be.
#[derive(Debug)]
pub(crate) struct WaitingChanges {
    /// How many paths can wait.
    maximum: usize,
    /// The paths, each with its place in the order they came.
    paths: HashMap<PathBuf, usize>,
    /// Whether changes were lost. Then no paths wait, because everything is looked at again.
    are_changes_lost: bool,
}

impl WaitingChanges {
    /// Creates a list without changes, in which at most `maximum` paths can wait.
    pub(crate) fn new(maximum: usize) -> Self {
        Self { maximum, paths: HashMap::new(), are_changes_lost: false }
    }

    /// Adds a change at `path`. When too many paths would wait, they all become one loss.
    pub(crate) fn add(&mut self, path: PathBuf) {
        if self.are_changes_lost || self.paths.contains_key(&path) {
            return;
        }
        let place = self.paths.len();
        if place < self.maximum {
            self.paths.insert(path, place);
        } else {
            self.add_loss();
        }
    }

    /// Adds that changes were lost, which replaces the paths that wait.
    pub(crate) fn add_loss(&mut self) {
        self.are_changes_lost = true;
        self.paths = HashMap::new();
    }

    /// Returns everything that waits as one event and starts again without changes, or returns `None` when nothing waits.
    pub(crate) fn take(&mut self) -> Option<FolderWatchEvent> {
        if mem::take(&mut self.are_changes_lost) {
            return Some(FolderWatchEvent::ChangesLost);
        }
        if self.paths.is_empty() {
            return None;
        }
        let mut paths: Vec<(PathBuf, usize)> = mem::take(&mut self.paths).into_iter().collect();
        paths.sort_unstable_by_key(|(_, place)| *place);
        Some(FolderWatchEvent::Changed { paths: paths.into_iter().map(|(path, _)| path).collect() })
    }
}

#[cfg(test)]
#[path = "../tests/unit/waiting_changes.rs"]
mod tests;
