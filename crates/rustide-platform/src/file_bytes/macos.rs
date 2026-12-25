//! How files on macOS are opened. The system cannot keep others from writing a file, and has no way to make one without a name, so nothing is promised here and
//! every file is read into memory.

use std::{fs::File, io, path::Path};

use crate::file_bytes::{OpenedFile, unlinked};

/// Opens the file at `path` for reading. Others can change it.
///
/// # Errors
///
/// Returns the error of the operating system.
pub(crate) fn open(path: &Path) -> io::Result<OpenedFile> {
    Ok(OpenedFile { file: File::open(path)?, is_unchanging: false })
}

/// Creates a file on the drive of `folder` that has no name any more, so that it is gone once it is closed, also when this program crashes.
///
/// # Errors
///
/// Returns the error of the operating system when that is not possible.
pub(crate) fn create(folder: &Path, _length: u64) -> io::Result<OpenedFile> {
    Ok(OpenedFile { file: unlinked::create(folder)?, is_unchanging: false })
}
