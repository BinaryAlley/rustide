//! The [`PathKey`] type.

use std::{
    cmp::Ordering,
    path::{Path, PathBuf},
};

use rustide_platform::{DISKS_USUALLY_IGNORE_CASE, part_key, small_letter};

/// Ends each name in the folded path. It comes before every character of a name, so that a folder's files come before its neighbors whose names begin alike.
const END_OF_NAME: char = '\0';

/// The place of a file among others, and what tells whether two paths name the same one.
///
/// Files are ordered folder by folder without regard to capitals (FINDFILES-041). Two keys are equal when the paths are the same
/// ([`rustide_platform::is_same_path`]), so that a search finds the open document of a file among many as the documents themselves do.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct PathKey {
    /// The names of the folders and the file in small letters, each with [`END_OF_NAME`] behind it.
    folded: String,
    /// The path itself, where `folded` does not tell it from others.
    exact: Option<PathBuf>,
}

impl PathKey {
    /// Creates the key of `path`, which is normalized.
    pub(crate) fn new(path: &Path) -> Self {
        let mut folded = String::new();
        for component in path.components() {
            folded.extend(part_key(component).chars().map(small_letter));
            folded.push(END_OF_NAME);
        }
        let is_told_apart = DISKS_USUALLY_IGNORE_CASE && path.to_str().is_some();
        Self { folded, exact: (!is_told_apart).then(|| path.to_path_buf()) }
    }

    /// Returns the names of the folders in which the file lies below the folder with the key `base`, in small letters and from the outermost on, or `None` when
    /// it does not lie in that folder.
    pub(crate) fn folders_below(&self, base: &Self) -> Option<Vec<&str>> {
        let below = self.folded.strip_prefix(&base.folded)?;
        let mut names: Vec<&str> = below.split_terminator(END_OF_NAME).collect();
        names.pop();
        Some(names)
    }

    /// Returns the key of the folder that the file lies in.
    pub(crate) fn folder(&self) -> Self {
        let name_length = self.name().len().saturating_add(END_OF_NAME.len_utf8());
        let folded = self.folded.get(..self.folded.len().saturating_sub(name_length)).unwrap_or_default().to_owned();
        Self { folded, exact: self.exact.as_deref().map(|path| path.parent().unwrap_or(path).to_path_buf()) }
    }

    /// Returns the name of the file, in small letters.
    pub(crate) fn name(&self) -> &str {
        self.folded.trim_end_matches(END_OF_NAME).rsplit(END_OF_NAME).next().unwrap_or_default()
    }

    /// Returns the whole path in small letters, with `separator` between the names and before the first one when there is no drive.
    pub(crate) fn whole_path(&self, separator: char) -> String {
        let mut text = String::new();
        for (index, name) in self.folded.split_terminator(END_OF_NAME).enumerate() {
            // The root has a separator as its name.
            if matches!(name, "/" | "\\") {
                continue;
            }
            if index > 0 {
                text.push(separator);
            }
            text.push_str(name);
        }
        text
    }

    /// Returns how many names the path has before that of the file: those of the folders, the root, and the drive where there is one.
    pub(crate) fn folder_count(&self) -> usize {
        self.folded.matches(END_OF_NAME).count().saturating_sub(1)
    }

    /// Returns how many of those names, from the first on, are also the first ones of `other`.
    pub(crate) fn shared_folder_count(&self, other: &Self) -> usize {
        let names = self.folded.split_terminator(END_OF_NAME).zip(other.folded.split_terminator(END_OF_NAME));
        names.take_while(|(name, other_name)| name == other_name).count().min(self.folder_count()).min(other.folder_count())
    }

    /// Returns the key as a path, for what is kept by path. It names no file.
    pub(crate) fn as_path(&self) -> &Path {
        self.exact.as_deref().unwrap_or_else(|| Path::new(&self.folded))
    }
}

impl Ord for PathKey {
    /// Names that differ only in capitals are told apart folder by folder, so that the files of `Docs` and `docs` are not mixed where these are two folders.
    fn cmp(&self, other: &Self) -> Ordering {
        if let (Some(path), Some(other_path)) = (&self.exact, &other.exact) {
            let names = self.folded.split_terminator(END_OF_NAME).zip(path.components());
            names.cmp(other.folded.split_terminator(END_OF_NAME).zip(other_path.components()))
        } else {
            self.folded.cmp(&other.folded).then_with(|| self.exact.cmp(&other.exact))
        }
    }
}

impl PartialOrd for PathKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

#[cfg(test)]
#[path = "../tests/unit/path_key.rs"]
mod tests;
