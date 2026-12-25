//! The [`HeapSnapshotStage`] type.

/// What a heap snapshot is doing (MEMPROF-033).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum HeapSnapshotStage {
    /// The runtime collects what nobody holds any more.
    Collecting,
    /// The runtime tells what is on the heap.
    Telling,
}
