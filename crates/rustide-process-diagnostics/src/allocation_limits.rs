//! The [`AllocationLimits`] type.

use std::time::Duration;

use crate::{heap_snapshot_limits::HeapSnapshotLimits, runtime_access::AccessLimits};

/// How long is waited for what a runtime tells about allocations and methods.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AllocationLimits {
    /// How long each access to the runtime may last.
    pub(crate) access: AccessLimits,
    /// How much session time the runtime has to answer.
    pub(crate) begin_limit: Duration,
    /// How long the runtime is left alone before it is asked a second time for all of its methods (MEMPROF-098).
    pub(crate) first_pause: Duration,
    /// How long at most, since each pause is twice as long as the one before.
    pub(crate) longest_pause: Duration,
    /// How long the runtime may take to tell all of its methods.
    pub(crate) methods_limit: Duration,
}

impl Default for AllocationLimits {
    fn default() -> Self {
        let snapshot = HeapSnapshotLimits::default();
        Self {
            access: snapshot.access(),
            begin_limit: snapshot.begin_limit,
            first_pause: Duration::from_secs(2),
            longest_pause: Duration::from_secs(30),
            methods_limit: Duration::from_secs(120),
        }
    }
}
