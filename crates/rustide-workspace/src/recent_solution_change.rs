//! The [`RecentSolutionChange`] type.

use std::path::{Path, PathBuf};

use rustide_platform::is_same_path;

use crate::RecentSolutionsFile;

/// What happened to a solution on the list of those that were open last (RECENTSLN-002, RECENTSLN-004).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecentSolutionChange {
    /// The solution at this path was opened.
    Opened(PathBuf),
    /// The solution at this path was taken off the list.
    Removed(PathBuf),
}

impl RecentSolutionChange {
    /// Changes `solutions`, the one opened last first, accordingly: each is there once, and those opened longest ago make room.
    pub fn apply(&self, solutions: &mut Vec<PathBuf>) {
        let path = self.path();
        solutions.retain(|solution| !is_same_path(solution, path));
        if let Self::Opened(opened) = self {
            solutions.insert(0, opened.clone());
        }
        solutions.truncate(RecentSolutionsFile::CAPACITY);
    }

    /// Returns the path of the solution.
    fn path(&self) -> &Path {
        match self {
            Self::Opened(path) | Self::Removed(path) => path,
        }
    }
}
