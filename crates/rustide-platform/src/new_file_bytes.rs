//! The [`NewFileBytes`] type.

use std::{
    io::{self, Write as _},
    path::Path,
};

use crate::{
    FileBytes,
    file_bytes::{OpenedFile, system},
    private_folder::create_private_folder,
};

/// A file that is written from its beginning to its end, whose length is known before, and that then becomes [`FileBytes`].
///
/// The file is only for this program: nobody else can write it, and it is gone once this or the [`FileBytes`] are dropped, also when the program crashes. The
/// calls block, so they belong on a background thread.
#[derive(Debug)]
pub struct NewFileBytes {
    /// The file.
    opened: OpenedFile,
    /// How many bytes are still to be written.
    missing: u64,
}

impl NewFileBytes {
    /// Creates a file for `length` bytes in `folder`, which is created too when it is missing, for this user alone. Windows and most file systems of Linux set
    /// the room aside at once.
    ///
    /// # Errors
    ///
    /// Returns the error of the operating system when that is not possible, for example because the drive has less room.
    pub fn create_in(folder: &Path, length: u64) -> io::Result<Self> {
        create_private_folder(folder)?;
        Ok(Self { opened: system::create(folder, length)?, missing: length })
    }

    /// Writes `bytes` behind those that are there. Each call is one of the operating system, so large pieces are faster.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`FileTooLarge`](io::ErrorKind::FileTooLarge) when they are more than are missing, and then writes none of them, and otherwise
    /// the error of the operating system. Some of the bytes may have been written then, so the file is of no more use.
    pub fn write(&mut self, bytes: &[u8]) -> io::Result<()> {
        let count = u64::try_from(bytes.len()).map_err(io::Error::other)?;
        let missing = self.missing.checked_sub(count).ok_or(io::ErrorKind::FileTooLarge)?;
        self.opened.file.write_all(bytes)?;
        self.missing = missing;
        Ok(())
    }

    /// Returns the bytes of the file once all are written.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`UnexpectedEof`](io::ErrorKind::UnexpectedEof) when some are missing, and what [`FileBytes::open`] returns.
    pub fn finish(self) -> io::Result<FileBytes> {
        if self.missing > 0 {
            return Err(io::ErrorKind::UnexpectedEof.into());
        }
        FileBytes::from_opened(self.opened)
    }
}
