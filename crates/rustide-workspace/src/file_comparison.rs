//! The [`FileComparison`] type.

use std::{
    fs, io,
    path::{Path, PathBuf},
};

use crate::{CopyDiskState, FileFingerprint};

/// What is needed to find out how the file of a copy that was left behind is now (RECOVER-033). It needs nothing else of the copy, because the file can be on a
/// drive that does not answer, and nobody else is to wait for that.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileComparison {
    /// The file.
    path: PathBuf,
    /// The fingerprint of what saving the copy would write, or `None` when it cannot be written in its encoding.
    saved: Option<FileFingerprint>,
    /// The fingerprint of what the file held when the changes were made to it, if that is known.
    base: Option<FileFingerprint>,
}

impl FileComparison {
    /// Compares the file at `path` with a copy that would be `saved` as this and whose changes were made to `base`.
    pub(crate) const fn new(path: PathBuf, saved: Option<FileFingerprint>, base: Option<FileFingerprint>) -> Self {
        Self { path, saved, base }
    }

    /// Reads the file and returns how it is now. This blocks for as long as its drive takes to answer.
    pub fn disk_state(&self) -> CopyDiskState {
        match fingerprint_if_as_long(&self.path, [self.saved, self.base]) {
            Ok(None) => CopyDiskState::Changed,
            Ok(current) if current == self.saved => CopyDiskState::SameAsCopy,
            Ok(current) if current == self.base => CopyDiskState::Unchanged,
            Ok(Some(_)) => CopyDiskState::Changed,
            Err(error) if error.kind() == io::ErrorKind::NotFound => CopyDiskState::Missing,
            Err(error) => CopyDiskState::Unreadable { reason: error.to_string() },
        }
    }
}

/// Returns the fingerprint of the file at `path`, or `None` when it is not as long as one of `expected`, because it need not be read then.
///
/// # Errors
///
/// Returns the error of the operating system when the file cannot be read.
fn fingerprint_if_as_long(path: &Path, expected: [Option<FileFingerprint>; 2]) -> io::Result<Option<FileFingerprint>> {
    let metadata = fs::metadata(path)?;
    if !metadata.is_file() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "this is not a file"));
    }
    if !expected.into_iter().flatten().any(|fingerprint| fingerprint.length() == metadata.len()) {
        return Ok(None);
    }
    Ok(Some(FileFingerprint::of(&fs::read(path)?)))
}
