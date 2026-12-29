//! The [`RecentFiles`] type.

use std::path::{Path, PathBuf};

use rustide_platform::is_same_path;

/// The most files that are remembered.
const MAXIMUM_COUNT: usize = 100;

/// The files that were the active document since the solution was opened, the last one first (GOTOALL-005).
#[derive(Debug, Default)]
pub(crate) struct RecentFiles {
    /// The files, each once.
    paths: Vec<PathBuf>,
}

impl RecentFiles {
    /// Notes that the document at `path` is the active one.
    pub(crate) fn note(&mut self, path: &Path) {
        if self.paths.first().is_some_and(|first| first == path) {
            return;
        }
        self.paths.retain(|known| !is_same_path(known, path));
        self.paths.insert(0, path.to_path_buf());
        self.paths.truncate(MAXIMUM_COUNT);
    }

    /// Forgets all of them, because another solution is open.
    pub(crate) fn clear(&mut self) {
        self.paths.clear();
    }

    /// Returns them, without the active document.
    pub(crate) fn without<'files>(&'files self, active: Option<&'files Path>) -> impl Iterator<Item = &'files Path> {
        self.paths.iter().map(PathBuf::as_path).filter(move |path| active.is_none_or(|shown| !is_same_path(shown, path)))
    }
}

#[cfg(test)]
#[path = "../tests/unit/recent_files.rs"]
mod tests;
