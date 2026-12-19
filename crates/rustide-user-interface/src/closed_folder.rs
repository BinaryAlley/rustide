//! The [`ClosedFolder`] type.

use std::path::{Path, PathBuf};

use rustide_platform::PathDestination;

/// A folder that is closed to AI agents with everything in it, and what an agent is told that tries to use it. [`crate::ClosedFolders`] holds them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClosedFolder {
    /// The folder as it is named.
    path: PathBuf,
    /// Where that leads, once somebody looked.
    followed_path: Option<PathBuf>,
    /// What an agent is told.
    refusal: &'static str,
}

impl ClosedFolder {
    /// Closes `folder`, whether it exists or not, and whoever is refused gets the sentence `refusal`. The disk is not asked, so when the name leads through a
    /// link, the folder behind it is closed only after [`ClosedFolder::follow`].
    pub fn new(folder: impl Into<PathBuf>, refusal: &'static str) -> Self {
        Self { path: folder.into(), followed_path: None, refusal }
    }

    /// Also closes the folder that the name leads to now, which can have another name. This reads the disk, so it belongs on a background thread.
    #[must_use]
    pub fn follow(self) -> Self {
        let followed_path = PathDestination::of(&self.path).path().map(Path::to_path_buf);
        Self { followed_path: followed_path.or(self.followed_path), ..self }
    }

    /// Returns what an agent is told that tries to use this folder or something in it.
    pub(crate) const fn refusal(&self) -> &'static str {
        self.refusal
    }

    /// Returns whether `destination` is this folder or lies in it.
    pub(crate) fn contains(&self, destination: &PathDestination) -> bool {
        destination.lies_in(&self.path) || self.followed_path.as_ref().is_some_and(|folder| destination.lies_in(folder))
    }
}

#[cfg(test)]
#[path = "../tests/unit/closed_folder.rs"]
mod tests;
