//! The [`ChangedFiles`] type.

use std::path::{Path, PathBuf};

use crate::{FilePresence, named_file::NamedFile};

/// Files that something other than a file operation of the Solution Explorer has made, changed or removed, such as a checkout of Git, and which of them are
/// there now. [`SolutionSession::compare`](crate::SolutionSession::compare) finds out what that means for the projects (OUTSIDE-066).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChangedFiles {
    /// The files that are there, sorted.
    present: Vec<NamedFile>,
    /// The files that are gone, sorted.
    gone: Vec<NamedFile>,
}

impl ChangedFiles {
    /// Looks on the disk which of the files at `paths`, all absolute, are there. One of which nobody can tell is left out. This asks the disk for each, so it
    /// belongs on a background thread.
    pub fn on_disk<'paths>(paths: impl IntoIterator<Item = &'paths Path>) -> Self {
        let (mut present, mut gone) = (Vec::new(), Vec::new());
        for path in paths {
            match FilePresence::of(path) {
                FilePresence::Present => present.push(path.to_path_buf()),
                FilePresence::Gone => gone.push(path.to_path_buf()),
                FilePresence::Unreachable => {}
            }
        }
        Self::new(present, gone)
    }

    /// Creates the value for files of which it is known that those at `present` are there and those at `gone` are not.
    pub(crate) fn new(present: impl IntoIterator<Item = PathBuf>, gone: impl IntoIterator<Item = PathBuf>) -> Self {
        Self { present: NamedFile::sorted(present), gone: NamedFile::sorted(gone) }
    }

    /// Returns the paths of all the files, whether they are there or gone.
    pub(crate) fn paths(&self) -> impl Iterator<Item = &Path> {
        self.present.iter().chain(&self.gone).map(NamedFile::path)
    }

    /// Returns the files that are there, sorted.
    pub(crate) fn present(&self) -> &[NamedFile] {
        &self.present
    }

    /// Returns the files that are gone, sorted.
    pub(crate) fn gone(&self) -> &[NamedFile] {
        &self.gone
    }
}

#[cfg(test)]
#[path = "../tests/unit/changed_files.rs"]
mod tests;
