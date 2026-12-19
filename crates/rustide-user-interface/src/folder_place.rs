//! The [`FolderPlace`] type.

use std::path::{Path, PathBuf};

use rustide_platform::PathDestination;

/// A folder by its name and, once somebody looked, by where that leads. [`crate::FileAccess`] compares files with it, with and without asking the disk.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderPlace {
    /// The folder as it is named.
    path: PathBuf,
    /// Where that led when somebody looked.
    followed_path: Option<PathBuf>,
}

impl FolderPlace {
    /// Names `folder`, whether it exists or not, without asking the disk.
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self { path: folder.into(), followed_path: None }
    }

    /// Names `folder`, which led to `followed_path` when somebody looked, or nobody could say.
    pub fn with_followed_path(folder: impl Into<PathBuf>, followed_path: Option<PathBuf>) -> Self {
        Self { path: folder.into(), followed_path }
    }

    /// Finds out where the name leads now, which can have another name. This reads the disk, so it belongs on a background thread.
    #[must_use]
    pub fn follow(self) -> Self {
        let followed_path = PathDestination::of(&self.path).path().map(Path::to_path_buf);
        Self { followed_path: followed_path.or(self.followed_path), ..self }
    }

    /// Returns the folder as it is named.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Returns where the name led when somebody looked, or `None` when nobody did or nobody can say.
    pub fn followed_path(&self) -> Option<&Path> {
        self.followed_path.as_deref()
    }

    /// Returns whether `destination` is this folder or lies in it by either name. Names that differ only in case count as the same where disks usually ignore
    /// it, so this is for refusing, and for what the disk decides afterwards.
    pub(crate) fn may_hold(&self, destination: &PathDestination) -> bool {
        destination.lies_in(&self.path) || self.followed_path.as_ref().is_some_and(|folder| destination.lies_in(folder))
    }

    /// Returns whether `destination`, which was followed, is this folder or lies in it. It is for allowing: what counts is where both lead. Until somebody
    /// looked where the folder's name leads, the name has to do.
    pub(crate) fn holds(&self, destination: &PathDestination) -> bool {
        match &self.followed_path {
            Some(folder) => destination.path().is_some_and(|path| path.starts_with(folder)),
            None => destination.lies_in(&self.path),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/folder_place.rs"]
mod tests;
