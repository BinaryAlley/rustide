//! The [`FileKey`] type.

use std::{borrow::Borrow, path::Path, sync::Arc};

use rustide_platform::{normalize_lexically, part_key};

/// What tells a file apart from every other one, however its path is written: with other separators, with parts that lead up and down again, and with
/// other capitals where disks take those for the same.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FileKey(Arc<str>);

impl FileKey {
    /// Returns the key of the file at `path`. It asks the disk nothing, so two links to one file have two keys.
    pub fn of(path: &Path) -> Self {
        let parts: Vec<String> = normalize_lexically(path).components().map(part_key).collect();
        Self(parts.join("/").into())
    }

    /// Returns the key as a path, for what is kept by path. It names no file.
    pub fn as_path(&self) -> &Path {
        Path::new(&*self.0)
    }
}

impl Borrow<str> for FileKey {
    /// Returns the text of the key, by which what is kept by key is found again from [`FileKey::as_path`].
    fn borrow(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
#[path = "../tests/unit/file_key.rs"]
mod tests;
