//! The [`PathMap`] type.

use std::{
    collections::HashMap,
    mem,
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::{is_same_path, path_after_rename, path_destination::part_key};

/// Values by paths that are written plainly ([`crate::plain_path`]), in which another spelling of a path counts as that path ([`is_same_path`]). It finds one
/// among many without comparing it with each, and never looks at the disk.
///
/// This is what keeps something for each file when the paths come from different places: a project can write a path with other capitals than the document was
/// opened with.
#[derive(Debug, Clone)]
pub struct PathMap<Value> {
    /// The paths as they were written first, with their values, by what [`path_key`] returns for them. It has the whole path in it, because a solution can
    /// have thousands of files with the same name.
    entries: HashMap<String, Vec<(Arc<Path>, Value)>>,
    /// How many paths there are.
    count: usize,
}

impl<Value> PathMap<Value> {
    /// Returns whether there is no path.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Returns how many paths there are.
    pub const fn len(&self) -> usize {
        self.count
    }

    /// Returns the paths as they were written first, in no particular order.
    pub fn paths(&self) -> impl Iterator<Item = &Path> {
        self.entries().map(|(path, _)| path)
    }

    /// Returns the paths as they were written first, each with its value, in no particular order.
    pub fn entries(&self) -> impl Iterator<Item = (&Path, &Value)> {
        self.entries.values().flatten().map(|(path, value)| (path.as_ref(), value))
    }

    /// Returns the value of `path`, however it is spelled.
    pub fn get(&self, path: &Path) -> Option<&Value> {
        if self.entries.is_empty() {
            return None;
        }
        self.entries.get(&path_key(path))?.iter().find(|(known, _)| is_same_path(known, path)).map(|(_, value)| value)
    }

    /// Returns the value of `path`, however it is spelled, to change it.
    pub fn get_mut(&mut self, path: &Path) -> Option<&mut Value> {
        if self.entries.is_empty() {
            return None;
        }
        self.entries.get_mut(&path_key(path))?.iter_mut().find(|(known, _)| is_same_path(known, path)).map(|(_, value)| value)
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
        self.entries.entry(path_key(path)).or_default().push((Arc::from(path), value));
        self.count += 1;
        None
    }

    /// Takes the value of `path` out, however it is spelled.
    pub fn remove(&mut self, path: &Path) -> Option<Value> {
        let key = path_key(path);
        let same_key = self.entries.get_mut(&key)?;
        let index = same_key.iter().position(|(known, _)| is_same_path(known, path))?;
        let (_, value) = same_key.swap_remove(index);
        if same_key.is_empty() {
            self.entries.remove(&key);
        }
        self.count -= 1;
        Some(value)
    }

    /// Moves the values of `old` and of every path below it to where these are once `old` is called `new`, in place of what was known there
    /// ([`path_after_rename`]). It takes a look at every path.
    pub fn rename(&mut self, old: &Path, new: &Path) {
        let mut moved = Vec::new();
        let paths: Vec<(PathBuf, PathBuf)> = self.paths().filter_map(|path| Some((path.to_path_buf(), path_after_rename(path, old, new)?))).collect();
        for (path, renamed) in paths {
            moved.extend(self.remove(&path).map(|value| (renamed, value)));
        }
        self.retain(|path, _| path_after_rename(path, new, new).is_none());
        for (path, value) in moved {
            self.insert(&path, value);
        }
    }

    /// Keeps only the values for which `should_keep` holds, which gets each path as it was written first.
    pub fn retain(&mut self, mut should_keep: impl FnMut(&Path, &mut Value) -> bool) {
        self.entries.retain(|_, same_key| {
            same_key.retain_mut(|(path, value)| should_keep(path, value));
            !same_key.is_empty()
        });
        self.count = self.entries.values().map(Vec::len).sum();
    }
}

impl<Value> Default for PathMap<Value> {
    fn default() -> Self {
        Self { entries: HashMap::new(), count: 0 }
    }
}

/// Returns what `path` has in common with every other spelling of it, as [`is_same_path`] compares them. Other paths have it in common only when they have
/// names that are not text.
fn path_key(path: &Path) -> String {
    let mut key = String::new();
    for part in path.components() {
        key.push_str(&part_key(part));
        key.push('/');
    }
    key
}

#[cfg(test)]
#[path = "../tests/unit/path_map.rs"]
mod tests;
