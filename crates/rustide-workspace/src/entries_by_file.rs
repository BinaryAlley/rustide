//! The [`EntriesByFile`] type.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::Arc,
};

use rustide_platform::PathMap;

use crate::{ErrorListEntryId, entry_order::file_order};

/// Which entries of the Error List are about each file. Another spelling of its path means the same file ([`PathMap`]).
///
/// The entries are kept by the path as it was reported, because comparing spellings costs more than looking up a path: a build that reports thousands of
/// entries about a file pays for that once.
#[derive(Debug, Default)]
pub(crate) struct EntriesByFile {
    /// The entries of each path as it was reported.
    files: HashMap<PathBuf, FileEntries>,
    /// The paths in `files` that mean the same file, by any of them.
    spellings: PathMap<Vec<PathBuf>>,
}

/// The entries that were reported with one path.
#[derive(Debug)]
struct FileEntries {
    /// What the file is ordered by.
    order: Arc<str>,
    /// The entries.
    ids: HashSet<ErrorListEntryId>,
}

impl EntriesByFile {
    /// Notes that the entry `id` is about the file at `path`, and returns what that file is ordered by.
    pub(crate) fn add(&mut self, path: &Path, id: ErrorListEntryId) -> Arc<str> {
        if let Some(file) = self.files.get_mut(path) {
            file.ids.insert(id);
            return Arc::clone(&file.order);
        }
        let order = file_order(path);
        self.files.insert(path.to_path_buf(), FileEntries { order: Arc::clone(&order), ids: HashSet::from([id]) });
        if let Some(spellings) = self.spellings.get_mut(path) {
            spellings.push(path.to_path_buf());
        } else {
            self.spellings.insert(path, vec![path.to_path_buf()]);
        }
        order
    }

    /// Forgets the entry `id`, which was added with `path`, spelled in the same way.
    pub(crate) fn remove(&mut self, path: &Path, id: ErrorListEntryId) {
        let Some(file) = self.files.get_mut(path) else { return };
        file.ids.remove(&id);
        if !file.ids.is_empty() {
            return;
        }
        self.files.remove(path);
        if let Some(spellings) = self.spellings.get_mut(path) {
            spellings.retain(|known| known != path);
            if spellings.is_empty() {
                self.spellings.remove(path);
            }
        }
    }

    /// Returns the entries about the file at `path`, however it is spelled, in no particular order.
    pub(crate) fn ids(&self, path: &Path) -> impl Iterator<Item = ErrorListEntryId> {
        let files = self.spellings.get(path).into_iter().flatten().filter_map(|spelled| self.files.get(spelled));
        files.flat_map(|file| file.ids.iter().copied())
    }
}

#[cfg(test)]
#[path = "../tests/unit/entries_by_file.rs"]
mod tests;
