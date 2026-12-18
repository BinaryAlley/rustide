//! The [`FollowedFolder`] type.

use std::path::{Path, PathBuf};

use crate::FolderDepth;

/// A folder that a [`FolderWatch`](crate::FolderWatch) follows.
#[derive(Debug)]
pub(crate) struct FollowedFolder {
    /// The folder as it was given.
    pub(crate) path: PathBuf,
    /// The folder as the operating system names it.
    pub(crate) real_path: PathBuf,
    /// How deep it is followed.
    pub(crate) depth: FolderDepth,
}

impl FollowedFolder {
    /// Returns the path to report for a change at `real_path`, or `None` when that is not something that is followed in this folder.
    pub(crate) fn reported_path(&self, real_path: &Path) -> Option<PathBuf> {
        let inner_path = real_path.strip_prefix(&self.real_path).ok()?;
        let is_inside = match self.depth {
            FolderDepth::FolderOnly => inner_path.components().count() == 1,
            FolderDepth::WithSubfolders => !inner_path.as_os_str().is_empty(),
        };
        is_inside.then(|| self.path.join(inner_path))
    }
}

#[cfg(test)]
#[path = "../tests/unit/followed_folder.rs"]
mod tests;
