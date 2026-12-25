//! The [`PathSet`] type.

use std::path::{Path, PathBuf};

use crate::PathMap;

/// Paths written plainly ([`crate::plain_path`]), in which another spelling of a path counts as that path ([`crate::is_same_path`]). It finds one among many
/// without comparing it with each, and never looks at the disk.
#[derive(Debug, Clone, Default)]
pub struct PathSet {
    /// The paths.
    paths: PathMap<()>,
}

impl PathSet {
    /// Returns whether `path`, however it is spelled, is in the set.
    pub fn contains(&self, path: &Path) -> bool {
        self.paths.contains(path)
    }
}

impl Extend<PathBuf> for PathSet {
    fn extend<Paths: IntoIterator<Item = PathBuf>>(&mut self, paths: Paths) {
        for path in paths {
            self.paths.insert(&path, ());
        }
    }
}

impl FromIterator<PathBuf> for PathSet {
    fn from_iter<Paths: IntoIterator<Item = PathBuf>>(paths: Paths) -> Self {
        let mut set = Self::default();
        set.extend(paths);
        set
    }
}

#[cfg(test)]
#[path = "../tests/unit/path_set.rs"]
mod tests;
