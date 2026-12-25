//! The [`HeapFileWriter`] type.

use std::{
    fs::File,
    io::{BufWriter, Write as _},
    path::PathBuf,
};

use crate::{HeapSnapshotError, drive_space::DriveSpace, heap_event::HeapBlockKind, temporary_file::TemporaryFile};

/// How many bytes stand before the fields of each event in the file: the number of the event, and how many bytes its fields have.
pub(crate) const RECORD_HEADER_LENGTH: usize = 5;

/// How many bytes are collected before they are written.
const BUFFER_LENGTH: usize = 256 * 1024;

/// Writes the events that tell about a heap into a file, one after the other and as the runtime has sent them. The file is deleted when this is dropped, unless
/// [`Self::finish`] was called.
#[derive(Debug)]
pub(crate) struct HeapFileWriter {
    /// Writes into the file. It has to go before the file is deleted.
    writer: BufWriter<File>,
    /// The file.
    file: TemporaryFile,
    /// How many bytes were written.
    length: u64,
    /// Watches the drive.
    space: DriveSpace,
}

impl HeapFileWriter {
    /// Creates the file at `path`, on the drive that `space` watches.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::FileFailed`] when the drive has too little space, or the file cannot be created, also because there is one already.
    pub(crate) fn create(path: PathBuf, mut space: DriveSpace) -> Result<Self, HeapSnapshotError> {
        space.check()?;
        let (writer, file) = TemporaryFile::create(path)?;
        Ok(Self { writer: BufWriter::with_capacity(BUFFER_LENGTH, writer), file, length: 0, space })
    }

    /// Returns how many bytes were written.
    pub(crate) const fn length(&self) -> u64 {
        self.length
    }

    /// Writes an event of the kind `kind` with the fields `payload`.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::FileFailed`] when that cannot be written, or the drive has too little space.
    pub(crate) fn write(&mut self, kind: HeapBlockKind, payload: &[u8]) -> Result<(), HeapSnapshotError> {
        let length = u32::try_from(payload.len()).map_err(|_| HeapSnapshotError::FileFailed { reason: "an event is too large for it".to_owned() })?;
        let mut header = [kind.number(); RECORD_HEADER_LENGTH];
        for (place, byte) in header.iter_mut().skip(1).zip(length.to_le_bytes()) {
            *place = byte;
        }
        self.writer.write_all(&header)?;
        self.writer.write_all(payload)?;
        let written = u64::try_from(header.len() + payload.len()).unwrap_or(u64::MAX);
        self.length = self.length.saturating_add(written);
        self.space.take_written(written)
    }

    /// Writes what is not in the file yet, and returns the file.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::FileFailed`] when that cannot be written.
    pub(crate) fn finish(self) -> Result<TemporaryFile, HeapSnapshotError> {
        let Self { mut writer, file, .. } = self;
        writer.flush()?;
        drop(writer);
        Ok(file)
    }
}
