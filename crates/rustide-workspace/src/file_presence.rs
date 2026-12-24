//! The [`FilePresence`] type.

use std::{
    fs::{self, File},
    io,
    path::Path,
};

/// Whether a file that was there once is still there.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FilePresence {
    /// It is there and can be opened.
    Present,
    /// It is gone, or something else has its name now.
    Gone,
    /// Nobody can tell or read it at the moment, for example because its drive is not there.
    Unreachable,
}

impl FilePresence {
    /// Finds out whether the file at `path` is there. It asks the disk, which can take long for another computer, so it belongs on a background thread. The
    /// content is not read.
    pub fn of(path: &Path) -> Self {
        match fs::metadata(path) {
            Ok(metadata) if metadata.is_file() => File::open(path).map_or_else(|error| Self::after(&error, path), |_| Self::Present),
            Ok(_) => Self::Gone,
            Err(error) => Self::after(&error, path),
        }
    }

    /// Returns what `error` says about the file at `path`. Without its drive, nothing is known about the file.
    fn after(error: &io::Error, path: &Path) -> Self {
        let is_missing = matches!(error.kind(), io::ErrorKind::NotFound | io::ErrorKind::NotADirectory);
        if is_missing && path.ancestors().last().is_some_and(Path::exists) { Self::Gone } else { Self::Unreachable }
    }
}
