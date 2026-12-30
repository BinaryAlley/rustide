//! The [`SymbolResultFiles`] type: the files of the places in a results window, each kept once however many places it holds.

use std::{path::Path, sync::Arc};

use rustide_platform::PathMap;

/// A file with places of a results window.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct SymbolResultFile {
    /// Its position among the files of the window.
    pub(crate) number: usize,
    /// Its path.
    pub(crate) path: Arc<Path>,
    /// Its name without its folder.
    pub(crate) name: String,
    /// The whole path as text, as the Path column and the state show it.
    pub(crate) path_text: String,
}

impl SymbolResultFile {
    /// Creates the file at `path` with the position `number`.
    pub(crate) fn new(number: usize, path: &Path) -> Self {
        let path_text = path.to_string_lossy().into_owned();
        let name = path.file_name().map_or_else(|| path_text.clone(), |name| name.to_string_lossy().into_owned());
        Self { number, path: Arc::from(path), name, path_text }
    }
}

/// The files of the places in a results window, in the order in which they came.
#[derive(Debug, Default)]
pub(crate) struct SymbolResultFiles {
    /// The files by their paths, however those are spelled.
    by_path: PathMap<Arc<SymbolResultFile>>,
    /// How many files there are.
    count: usize,
}

impl SymbolResultFiles {
    /// Returns the file at `path`, and whether it is a new one.
    pub(crate) fn add(&mut self, path: &Path) -> (Arc<SymbolResultFile>, bool) {
        if let Some(known) = self.by_path.get(path) {
            return (Arc::clone(known), false);
        }
        let file = Arc::new(SymbolResultFile::new(self.count, path));
        self.count = self.count.saturating_add(1);
        self.by_path.insert(path, Arc::clone(&file));
        (file, true)
    }

    /// Returns the files.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &Arc<SymbolResultFile>> {
        self.by_path.entries().map(|(_, file)| file)
    }

    /// Returns how many files there are.
    pub(crate) const fn count(&self) -> usize {
        self.count
    }

    /// Returns the file at `path`, however that is spelled, when it has places.
    pub(crate) fn find(&self, path: &Path) -> Option<&Arc<SymbolResultFile>> {
        self.by_path.get(path)
    }
}

#[cfg(test)]
#[path = "../tests/unit/symbol_result_files.rs"]
mod tests;
