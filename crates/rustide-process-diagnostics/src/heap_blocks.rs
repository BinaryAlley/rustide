//! The [`HeapBlocks`] type.

use std::{
    fs::File,
    io::{BufReader, Read as _},
    path::Path,
};

use crate::{
    HeapBlock, HeapSnapshotError, byte_cursor::ByteCursor, heap_event::HeapBlockKind, heap_fields::HeapFields, heap_file_writer::RECORD_HEADER_LENGTH,
    told_heap::HeapFileSummary, trace_object_reader::MAXIMUM_BLOCK_SIZE,
};

/// How many bytes are read from the file at a time.
const BUFFER_LENGTH: usize = 256 * 1024;

/// Reads the file of a [`ToldHeap`](crate::ToldHeap), one block after the other. No more than one block is held in memory.
///
/// The file lies in a folder that other programs can write to, so it is checked again. Whether all objects are there is only known at the end.
#[derive(Debug)]
pub struct HeapBlocks {
    /// The file.
    file: BufReader<File>,
    /// What the file should have.
    summary: HeapFileSummary,
    /// How many bytes were read.
    position: u64,
    /// How many objects were read.
    object_count: u64,
    /// How many references were read.
    reference_count: u64,
    /// The fields of the last event. It is kept so that not every event needs new memory.
    payload: Vec<u8>,
}

impl HeapBlocks {
    /// Opens the file at `path`, which should have what `summary` says.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::FileFailed`] when it cannot be opened.
    pub(crate) fn open(path: &Path, summary: HeapFileSummary) -> Result<Self, HeapSnapshotError> {
        let file = BufReader::with_capacity(BUFFER_LENGTH, File::open(path)?);
        Ok(Self { file, summary, position: 0, object_count: 0, reference_count: 0, payload: Vec::new() })
    }

    /// Reads the next block, or returns `None` when that was all. Objects, references, roots and pairs come in the order in which the runtime has told them.
    /// This waits for the drive.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::FileFailed`] when the file cannot be read, or is no longer what was written.
    pub fn next_block(&mut self) -> Result<Option<HeapBlock>, HeapSnapshotError> {
        while self.position < self.summary.length {
            let is_before_collection = self.position < self.summary.start;
            let kind = self.read_event()?;
            if is_before_collection && kind != HeapBlockKind::Types {
                continue;
            }
            let block = HeapFields::new(&self.payload, self.summary.address_length).block(kind).map_err(|_| changed())?;
            if let HeapBlock::Objects(objects) = &block {
                self.object_count += count_of(objects);
            } else if let HeapBlock::References(targets) = &block {
                self.reference_count += count_of(targets);
            }
            return Ok(Some(block));
        }
        let is_complete = (self.object_count, self.reference_count) == (self.summary.object_count, self.summary.reference_count);
        if is_complete { Ok(None) } else { Err(changed()) }
    }

    /// Reads the next event into [`Self::payload`] and returns its kind.
    fn read_event(&mut self) -> Result<HeapBlockKind, HeapSnapshotError> {
        let mut header = [0; RECORD_HEADER_LENGTH];
        self.file.read_exact(&mut header)?;
        let mut fields = ByteCursor::new(&header);
        let number = fields.byte().map_err(|_| changed())?;
        let kind = HeapBlockKind::from_number(number).ok_or_else(changed)?;
        let length = usize::try_from(fields.number().map_err(|_| changed())?).ok().filter(|length| *length <= MAXIMUM_BLOCK_SIZE).ok_or_else(changed)?;
        self.payload.resize(length, 0);
        self.file.read_exact(&mut self.payload)?;
        self.position += count_of(&header) + count_of(&self.payload);
        Ok(kind)
    }
}

/// Returns how many `entries` there are.
fn count_of<Entry>(entries: &[Entry]) -> u64 {
    u64::try_from(entries.len()).unwrap_or(u64::MAX)
}

/// Returns the error for a file that has something else than what was written.
fn changed() -> HeapSnapshotError {
    HeapSnapshotError::FileFailed { reason: "it was changed after it was written".to_owned() }
}

#[cfg(test)]
#[path = "../tests/unit/heap_blocks.rs"]
mod tests;
