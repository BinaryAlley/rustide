//! The [`TemporaryFile`] type.

use std::{
    fs::{self, File, OpenOptions},
    io,
    path::{Path, PathBuf},
};

/// A file that is deleted when this is dropped. That waits for the operating system.
#[derive(Debug)]
pub(crate) struct TemporaryFile {
    /// Where it is.
    path: PathBuf,
}

impl TemporaryFile {
    /// Creates the file at `path` and opens it for writing.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the file cannot be created, also because there is one already, which stays as it is.
    pub(crate) fn create(path: PathBuf) -> io::Result<(File, Self)> {
        let file = OpenOptions::new().write(true).create_new(true).open(&path)?;
        Ok((file, Self { path }))
    }

    /// Takes over the file at `path`, which another process has written.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when there is none.
    pub(crate) fn existing(path: PathBuf) -> io::Result<(u64, Self)> {
        let length = fs::metadata(&path)?.len();
        Ok((length, Self { path }))
    }

    /// Returns where it is.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TemporaryFile {
    fn drop(&mut self) {
        if let Err(error) = fs::remove_file(&self.path) {
            tracing::warn!(%error, "the file of a heap snapshot could not be deleted");
        }
    }
}
