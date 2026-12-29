//! The [`MemorySnapshot`] and [`MemorySnapshotState`] types.

use std::{
    sync::Arc,
    time::{Duration, SystemTime},
};

use crate::{KeptHeap, MemorySnapshotError, MemorySnapshotId, MemorySnapshotProgress, snapshot_file::SnapshotFile, snapshot_work::SnapshotWork};

/// A snapshot of the memory of a program: a tile in the list (MEMPROF-030).
#[derive(Debug)]
pub struct MemorySnapshot {
    /// Which one it is.
    pub(crate) id: MemorySnapshotId,
    /// Its name.
    pub(crate) name: String,
    /// How many bytes the whole process had when the snapshot was asked for, if the operating system tells it.
    pub(crate) process_bytes: Option<u64>,
    /// How long the program stood still, once it goes on.
    pub(crate) standstill: Option<Duration>,
    /// Whether it is ready.
    pub(crate) state: MemorySnapshotState,
    /// The heap, as soon as the snapshot can be opened.
    pub(crate) heap: Option<KeptHeap>,
    /// The work that goes on.
    pub(crate) work: Option<Arc<SnapshotWork>>,
    /// While the retained sizes are worked out all the same, how many bytes of memory were missing for them.
    pub(crate) missing_before: Option<u64>,
    /// Why the last attempt to work out the retained sizes all the same has failed, if it has.
    pub(crate) attempt_error: Option<MemorySnapshotError>,
    /// When it was taken.
    pub(crate) taken_at: SystemTime,
    /// When it was asked for on the clock of its session, unless it was opened from a file.
    pub(crate) session_time: Option<Duration>,
    /// Why it could not be kept in a file, if that has failed.
    pub(crate) storage_error: Option<MemorySnapshotError>,
    /// Its file, if it has one.
    pub(crate) file: Option<Arc<SnapshotFile>>,
    /// Whether it was opened from a file, so that its types have other numbers than those of the session.
    pub(crate) is_opened: bool,
}

/// Whether a snapshot is ready.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemorySnapshotState {
    /// It is being taken or worked on, as [`MemorySnapshot::progress`] tells. It can be opened once it has a heap.
    Working,
    /// Everything is known.
    Complete,
    /// Everything but the retained sizes and what holds an object is known, because too little memory was free (MEMPROF-125).
    WithoutRetainedSizes {
        /// How many bytes were missing.
        missing: u64,
    },
    /// It has failed, for a reason that can be shown.
    Failed(MemorySnapshotError),
}

impl MemorySnapshot {
    /// Returns which one it is.
    pub const fn id(&self) -> MemorySnapshotId {
        self.id
    }

    /// Returns its name.
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Returns how many bytes the whole process had when the snapshot was asked for, once the snapshot can be opened and if the operating system tells it.
    pub const fn process_bytes(&self) -> Option<u64> {
        self.process_bytes
    }

    /// Returns how long the program stood still, once the snapshot can be opened.
    pub const fn standstill(&self) -> Option<Duration> {
        self.standstill
    }

    /// Returns whether it is ready.
    pub const fn state(&self) -> &MemorySnapshotState {
        &self.state
    }

    /// Returns why the last attempt to work out the retained sizes all the same has failed, which leaves the snapshot as it was (MEMPROF-125).
    pub const fn attempt_error(&self) -> Option<&MemorySnapshotError> {
        self.attempt_error.as_ref()
    }

    /// Returns when it was taken.
    pub const fn taken_at(&self) -> SystemTime {
        self.taken_at
    }

    /// Returns when it was asked for on the clock of its session, or `None` for one that was opened from a file (MEMPROF-025).
    pub const fn session_time(&self) -> Option<Duration> {
        self.session_time
    }

    /// Returns whether it is in a file, so that nothing is lost when its session is closed (MEMPROF-100).
    pub const fn is_in_file(&self) -> bool {
        self.file.is_some()
    }

    /// Returns why it could not be kept in a file, so that it is only in memory (MEMPROF-153). It is `None` when nobody has tried.
    pub const fn storage_error(&self) -> Option<&MemorySnapshotError> {
        self.storage_error.as_ref()
    }

    /// Returns whether it was opened from a file (MEMPROF-045, MEMPROF-102).
    pub const fn is_opened(&self) -> bool {
        self.is_opened
    }

    /// Returns whether deleting it deletes a file. That of the user stays.
    pub fn is_file_deleted(&self) -> bool {
        self.file.as_ref().is_some_and(|file| file.is_kept())
    }

    /// Returns the heap, as soon as the snapshot can be opened.
    pub const fn heap(&self) -> Option<&KeptHeap> {
        self.heap.as_ref()
    }

    /// Returns how far the work on it is, or `None` when nothing is worked on. That changes without any news, so whoever shows it looks again now and then.
    pub fn progress(&self) -> Option<MemorySnapshotProgress> {
        self.work.as_ref().map(|work| work.progress())
    }
}
