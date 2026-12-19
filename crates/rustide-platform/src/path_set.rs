//! The [`PathSet`] type.

use std::{
    collections::HashMap,
    ffi::OsStr,
    path::{Path, PathBuf},
};

use crate::is_same_path;

/// Paths written plainly ([`crate::plain_path`]), in which another spelling of a path counts as that path ([`is_same_path`]). It finds one among many without
/// comparing it with each, and never looks at the disk.
#[derive(Debug, Clone, Default)]
pub struct PathSet {
    /// The paths by the lower case of their last names. Paths that are the same always have that in common.
    paths: HashMap<String, Vec<PathBuf>>,
}

impl PathSet {
    /// Returns whether `path`, however it is spelled, is in the set.
    pub fn contains(&self, path: &Path) -> bool {
        self.paths.get(&name_key(path)).is_some_and(|known| known.iter().any(|own| is_same_path(own, path)))
    }
}

impl Extend<PathBuf> for PathSet {
    fn extend<Paths: IntoIterator<Item = PathBuf>>(&mut self, paths: Paths) {
        for path in paths {
            self.paths.entry(name_key(&path)).or_default().push(path);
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

/// Returns the last name of `path` with each character in lower case by itself, as [`is_same_path`] compares them.
fn name_key(path: &Path) -> String {
    path.file_name().map_or_default(OsStr::to_string_lossy).chars().flat_map(char::to_lowercase).collect()
}

#[cfg(test)]
#[path = "../tests/unit/path_set.rs"]
mod tests;
