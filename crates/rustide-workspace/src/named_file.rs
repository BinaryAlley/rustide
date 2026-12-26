//! The [`NamedFile`] type.

use std::path::{Path, PathBuf};

use crate::path_pattern::path_names;

/// A file with the [`path_names`] of its path, by which a sorted list of files finds those of a folder without looking at the others.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct NamedFile {
    /// The names, which decide the order.
    names: Vec<String>,
    /// The path as it was given.
    path: PathBuf,
}

impl NamedFile {
    /// Returns the files at `paths` in the order that [`Self::below`] needs, each once.
    pub(crate) fn sorted(paths: impl IntoIterator<Item = PathBuf>) -> Vec<Self> {
        let mut files: Vec<Self> = paths.into_iter().map(|path| Self { names: path_names(&path), path }).collect();
        files.sort_unstable();
        files.dedup();
        files
    }

    /// Returns those of the sorted `files` whose names begin with all of `folder`: the files in that folder and below it, or the one with just these names.
    pub(crate) fn below<'files>(files: &'files [Self], folder: &[String]) -> &'files [Self] {
        let start = files.partition_point(|file| file.names.as_slice() < folder);
        let from_start = files.get(start..).unwrap_or_default();
        let count = from_start.partition_point(|file| file.names.starts_with(folder));
        from_start.get(..count).unwrap_or_default()
    }

    /// Returns the names of the folders and the file, as [`path_names`] gives them.
    pub(crate) fn names(&self) -> &[String] {
        &self.names
    }

    /// Returns the path as it was given.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}
