//! The [`SurvivalLimits`] type.

use std::time::Duration;

use crate::{heap_snapshot_limits::HeapSnapshotLimits, runtime_access::AccessLimits};

/// How long is waited for what a runtime tells about the survivors of its collections, and how much that can be.
#[derive(Debug, Clone, Copy)]
pub(crate) struct SurvivalLimits {
    /// How long each access to the runtime may last.
    pub(crate) access: AccessLimits,
    /// How much session time the runtime has to answer.
    pub(crate) begin_limit: Duration,
    /// After how long without anything from the runtime everything that has happened before is there. A runtime sends what it has several times a second.
    pub(crate) quiet_time: Duration,
    /// How many stretches one collection can have, and how many can wait until it is known what has happened before them (MEMPROF-124).
    pub(crate) maximum_stretches: usize,
}

impl Default for SurvivalLimits {
    fn default() -> Self {
        let snapshot = HeapSnapshotLimits::default();
        Self { access: snapshot.access(), begin_limit: snapshot.begin_limit, quiet_time: Duration::from_secs(1), maximum_stretches: 4_000_000 }
    }
}
