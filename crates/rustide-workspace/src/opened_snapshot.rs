//! The [`OpenedSnapshot`] and [`SnapshotCopy`] types: a snapshot on its way out of a file and into one.

use std::{path::Path, sync::Arc};

use rustide_heap_snapshot::AnalysisProgress;
use rustide_platform::{FileBytes, NewFileBytes};

use crate::{
    KeptHeap, MemorySnapshotError, SnapshotFileError, snapshot_description::SnapshotDescription, snapshot_file::SnapshotFile, written_snapshot::WrittenSnapshot,
};

/// A snapshot that was read from a file, for a session of its own or for one with others (MEMPROF-045, MEMPROF-102).
#[derive(Debug)]
pub struct OpenedSnapshot {
    /// The heap.
    pub(crate) heap: KeptHeap,
    /// What a person sees of it.
    pub(crate) description: SnapshotDescription,
    /// Its file.
    pub(crate) file: Arc<SnapshotFile>,
}

/// A snapshot that is saved to a file of the user (MEMPROF-102).
#[derive(Debug)]
pub struct SnapshotCopy {
    /// The heap.
    pub(crate) heap: KeptHeap,
    /// What a person sees of it.
    pub(crate) description: SnapshotDescription,
}

impl SnapshotCopy {
    /// Returns the content of the file, which is in a temporary file in `folder` until then. This takes long and belongs on a background thread.
    ///
    /// # Errors
    ///
    /// Returns a [`MemorySnapshotError`] when the temporary file cannot be written or `progress` is canceled.
    pub fn write_in(&self, folder: &Path, progress: &AnalysisProgress) -> Result<FileBytes, MemorySnapshotError> {
        let written = WrittenSnapshot::new(&self.heap, &self.description)?;
        let file = written.write(|length| NewFileBytes::create_in(folder, length), NewFileBytes::write, progress)?;
        Ok(file.finish().map_err(|error| SnapshotFileError::Unwritable { reason: error.to_string() })?)
    }
}
