//! The [`HeapSnapshotProgress`] type.

use crate::HeapSnapshotStage;

/// How far a heap snapshot is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HeapSnapshotProgress {
    /// What it is doing.
    pub stage: HeapSnapshotStage,
    /// How many objects were told so far.
    pub object_count: u64,
}
