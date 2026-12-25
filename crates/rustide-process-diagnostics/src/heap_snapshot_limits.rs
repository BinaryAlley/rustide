//! The [`HeapSnapshotLimits`] type.

use std::time::Duration;

use crate::{HeapSnapshotCapture, HeapSnapshotLimit, runtime_access::AccessLimits};

/// How long is waited for what in a heap snapshot, and how much it can have.
#[derive(Debug, Clone, Copy)]
pub(crate) struct HeapSnapshotLimits {
    /// The time from one attempt to reach the runtime to the next.
    pub(crate) retry_interval: Duration,
    /// How long one read from the runtime may last. This is also how long the thread goes on after the snapshot was canceled.
    pub(crate) longest_read: Duration,
    /// How long the runtime may take to stop after it was asked to, and to let the program go on after its collection.
    pub(crate) stopping_limit: Duration,
    /// How much session time the runtime has to begin with the collection (MEMPROF-039).
    pub(crate) begin_limit: Duration,
    /// How much session time may pass after that without anything from the runtime (MEMPROF-039).
    pub(crate) silence_limit: Duration,
    /// How many objects there can be.
    pub(crate) maximum_objects: u64,
    /// How many references there can be.
    pub(crate) maximum_references: u64,
    /// How many types there can be.
    pub(crate) maximum_types: u64,
    /// How many bytes have to be free on the drive (MEMPROF-107).
    pub(crate) minimum_free_space: u64,
    /// After how many written bytes the drive is asked for that again.
    pub(crate) free_space_interval: u64,
}

impl HeapSnapshotLimits {
    /// Returns those of them that hold for each access to the runtime.
    pub(crate) const fn access(self) -> AccessLimits {
        AccessLimits { retry_interval: self.retry_interval, longest_read: self.longest_read, stopping_limit: self.stopping_limit }
    }
}

impl Default for HeapSnapshotLimits {
    fn default() -> Self {
        Self {
            retry_interval: Duration::from_millis(100),
            longest_read: Duration::from_millis(200),
            stopping_limit: Duration::from_secs(1),
            begin_limit: Duration::from_secs(30),
            silence_limit: Duration::from_secs(60),
            maximum_objects: HeapSnapshotLimit::Objects.maximum(),
            maximum_references: HeapSnapshotLimit::References.maximum(),
            maximum_types: HeapSnapshotLimit::Types.maximum(),
            minimum_free_space: HeapSnapshotCapture::MINIMUM_FREE_SPACE,
            free_space_interval: HeapSnapshotCapture::FREE_SPACE_INTERVAL,
        }
    }
}
