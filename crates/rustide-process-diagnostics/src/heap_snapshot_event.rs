//! The [`HeapSnapshotEvent`] type.

use crate::{HeapSnapshotError, HeapSnapshotProgress, ToldHeap};

/// Something that a [`HeapSnapshotCapture`](crate::HeapSnapshotCapture) tells.
#[derive(Debug)]
pub enum HeapSnapshotEvent {
    /// The snapshot has gone on.
    Progressed(HeapSnapshotProgress),
    /// The runtime has told everything. Nothing follows.
    Finished(ToldHeap),
    /// There will be no snapshot. Nothing follows.
    Failed(HeapSnapshotError),
}
