//! The [`ToldHeap`] and [`HeapFileSummary`] types.

use std::{
    path::{Path, PathBuf},
    time::Duration,
};

use crate::{HeapBlocks, HeapSnapshotError, address_length::AddressLength, temporary_file::TemporaryFile};

/// Everything that a .NET runtime has told of its heap, in a file (MEMPROF-116).
///
/// This owns the file: dropping it deletes the file, which waits for the operating system, so it is better not done on the UI thread.
#[derive(Debug)]
pub struct ToldHeap {
    /// The file.
    file: TemporaryFile,
    /// What is in it.
    summary: HeapFileSummary,
    /// How long the program stood still.
    standstill: Duration,
}

/// What is known about the file of a heap snapshot when it was written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct HeapFileSummary {
    /// How many bytes it has.
    pub(crate) length: u64,
    /// Where the collection of the snapshot begins in it. Before that only the types count.
    pub(crate) start: u64,
    /// The number of the collection.
    pub(crate) collection_number: u32,
    /// How long an address is in the program.
    pub(crate) address_length: AddressLength,
    /// How many objects it has.
    pub(crate) object_count: u64,
    /// How many references it has.
    pub(crate) reference_count: u64,
}

impl ToldHeap {
    /// Creates the heap that is in `file` as `summary` says, for which the program stood still as long as `standstill`.
    pub(crate) const fn new(file: TemporaryFile, summary: HeapFileSummary, standstill: Duration) -> Self {
        Self { file, summary, standstill }
    }

    /// Takes over the file at `path`, into which the reader of dumps has written a heap in the same form (MEMPROF-113). The addresses of the program have
    /// `address_length` bytes, there are `object_count` objects with `reference_count` references, and the program stood still as long as `standstill`. None of
    /// this is believed: whoever reads the file finds out when it is not so.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::FileFailed`] when there is no such file, or no addresses with that length.
    pub fn from_dump(path: PathBuf, address_length: u32, (object_count, reference_count): (u64, u64), standstill: Duration) -> Result<Self, HeapSnapshotError> {
        let (length, file) = TemporaryFile::existing(path)?;
        let address_length = AddressLength::from_bytes(address_length)
            .map_err(|_| HeapSnapshotError::FileFailed { reason: "its addresses have an impossible length".to_owned() })?;
        // No collection was told, and nobody follows the objects of a dump.
        let summary = HeapFileSummary { length, start: 0, collection_number: 0, address_length, object_count, reference_count };
        Ok(Self { file, summary, standstill })
    }

    /// Returns where the file is.
    pub fn path(&self) -> &Path {
        self.file.path()
    }

    /// Returns how many objects there are.
    pub const fn object_count(&self) -> u64 {
        self.summary.object_count
    }

    /// Returns how many references the objects have. Each leads to an object, but the same one can be led to more than once.
    pub const fn reference_count(&self) -> u64 {
        self.summary.reference_count
    }

    /// Returns the number of the collection for the snapshot. The objects are where they are after it, and later collections have higher numbers.
    pub const fn collection_number(&self) -> u32 {
        self.summary.collection_number
    }

    /// Returns how long the program stood still for the snapshot by the clock of its runtime: from when that began to stop the threads until they went on.
    pub const fn standstill(&self) -> Duration {
        self.standstill
    }

    /// Opens the file for reading. Every call begins at the start again.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::FileFailed`] when the file cannot be opened.
    pub fn open(&self) -> Result<HeapBlocks, HeapSnapshotError> {
        HeapBlocks::open(self.path(), self.summary)
    }
}
