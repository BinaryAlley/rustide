//! The [`PathSet`] type.

use std::{
    mem,
    path::{Path, PathBuf},
};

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

    /// Returns whether there is no path in the set.
    pub fn is_empty(&self) -> bool {
        self.paths.is_empty()
    }

    /// Returns how many paths are in the set. Two spellings of one path count once.
    pub fn len(&self) -> usize {
        self.paths.len()
    }

    /// Returns whether a path is in both sets. It looks up each path of the smaller one in the other.
    pub fn intersects(&self, other: &Self) -> bool {
        let (small, large) = if self.len() <= other.len() { (self, other) } else { (other, self) };
        small.paths.paths().any(|path| large.contains(path))
    }

    /// Adds the paths of `other`. It looks up each path of the smaller set in the other one, so many small sets can be added to a large one.
    pub fn append(&mut self, mut other: Self) {
        if self.len() < other.len() {
            mem::swap(self, &mut other);
        }
        for path in other.paths.paths() {
            self.paths.insert(path, ());
        }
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
