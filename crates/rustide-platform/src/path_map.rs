//! The [`PathMap`] type.

use std::{collections::HashMap, ffi::OsStr, mem, path::Path, sync::Arc};

use crate::is_same_path;

/// Values by paths that are written plainly ([`crate::plain_path`]), in which another spelling of a path counts as that path ([`is_same_path`]). It finds one
/// among many without comparing it with each, and never looks at the disk.
///
/// This is what keeps something for each file when the paths come from different places: a project can write a path with other capitals than the document was
/// opened with.
#[derive(Debug, Clone)]
pub struct PathMap<Value> {
    /// The paths as they were written first, with their values, by the lower case of their last names. Paths that are the same always have that in common.
    entries: HashMap<String, Vec<(Arc<Path>, Value)>>,
}

impl<Value> PathMap<Value> {
    /// Returns the value of `path`, however it is spelled.
    pub fn get(&self, path: &Path) -> Option<&Value> {
        if self.entries.is_empty() {
            return None;
        }
        self.entries.get(&name_key(path))?.iter().find(|(known, _)| is_same_path(known, path)).map(|(_, value)| value)
    }

    /// Returns the value of `path`, however it is spelled, to change it.
    pub fn get_mut(&mut self, path: &Path) -> Option<&mut Value> {
        if self.entries.is_empty() {
            return None;
        }
        self.entries.get_mut(&name_key(path))?.iter_mut().find(|(known, _)| is_same_path(known, path)).map(|(_, value)| value)
    }

    /// Returns whether there is a value for `path`, however it is spelled.
    pub fn contains(&self, path: &Path) -> bool {
        self.get(path).is_some()
    }

    /// Gives `path` the value `value`, and returns the one that it had. The path stays spelled as it was at first.
    pub fn insert(&mut self, path: &Path, value: Value) -> Option<Value> {
        if let Some(known) = self.get_mut(path) {
            return Some(mem::replace(known, value));
        }
        self.entries.entry(name_key(path)).or_default().push((Arc::from(path), value));
        None
    }

    /// Takes the value of `path` out, however it is spelled.
    pub fn remove(&mut self, path: &Path) -> Option<Value> {
        let key = name_key(path);
        let same_name = self.entries.get_mut(&key)?;
        let index = same_name.iter().position(|(known, _)| is_same_path(known, path))?;
        let (_, value) = same_name.swap_remove(index);
        if same_name.is_empty() {
            self.entries.remove(&key);
        }
        Some(value)
    }

    /// Keeps only the values for which `should_keep` holds, which gets each path as it was written first.
    pub fn retain(&mut self, mut should_keep: impl FnMut(&Path, &mut Value) -> bool) {
        self.entries.retain(|_, same_name| {
            same_name.retain_mut(|(path, value)| should_keep(path, value));
            !same_name.is_empty()
        });
    }
}

impl<Value> Default for PathMap<Value> {
    fn default() -> Self {
        Self { entries: HashMap::new() }
    }
}

/// Returns the last name of `path` with each character in lower case by itself, as [`is_same_path`] compares them.
fn name_key(path: &Path) -> String {
    path.file_name().map_or_default(OsStr::to_string_lossy).chars().flat_map(char::to_lowercase).collect()
}

#[cfg(test)]
#[path = "../tests/unit/path_map.rs"]
mod tests;
