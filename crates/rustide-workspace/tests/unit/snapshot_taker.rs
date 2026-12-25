//! Unit tests for how the work on a snapshot ends.

use rustide_heap_snapshot::HeapSnapshotError;

use crate::{MemorySnapshotError, memory_session_news::SnapshotEnd, snapshot_taker::end_with};

/// Covers MEMPROF-125: when the memory went between the look at it and the work, the snapshot stays without the retained sizes, as if it had not been there
/// before. Anything else is a failure.
#[test]
fn end_with_when_the_memory_was_refused_should_keep_the_snapshot_without_the_sizes() {
    // Act
    let refused = end_with(Err(HeapSnapshotError::OutOfMemory { bytes: 9 }));
    let canceled = end_with(Err(HeapSnapshotError::Canceled));

    // Assert
    assert!(matches!(refused, Ok(SnapshotEnd::WithoutRetainedSizes(9))), "{refused:?}");
    assert!(matches!(canceled, Err(MemorySnapshotError::Unusable { error: HeapSnapshotError::Canceled })), "{canceled:?}");
}
