//! The [`MemorySnapshotProgress`] and [`MemorySnapshotStage`] types.

use std::time::Duration;

/// What is being done for a snapshot, in the order of time (MEMPROF-033, MEMPROF-034).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum MemorySnapshotStage {
    /// The runtime of the program is asked for its objects.
    Starting,
    /// The runtime collects what nobody holds any more.
    Collecting,
    /// The runtime tells what is on the heap. The program stands still.
    Telling,
    /// The runtime writes a dump of the program, for a snapshot with contents. The program stands still (MEMPROF-106).
    WritingDump,
    /// A process of its own reads the dump (MEMPROF-113). The program runs on.
    ReadingDump,
    /// The objects are read from the file with what the runtime has told. From here on the program runs on.
    ReadingObjects,
    /// The objects of each type are counted.
    CountingTypes,
    /// The objects are linked by their references.
    LinkingObjects,
    /// It is worked out what holds each object, and with it the retained sizes.
    FindingHolders,
    /// The snapshot is written to the file in which it is kept.
    WritingFile,
}

/// How far the work on a snapshot is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MemorySnapshotProgress {
    /// What is being done.
    pub stage: MemorySnapshotStage,
    /// How many objects the program has told so far, or were read from its dump.
    pub object_count: u64,
    /// How much of the present step is done, in the unit of [`Self::total`]. A stage can have several steps, each of which begins at 0 again.
    pub done: u64,
    /// How much work the present step has, or 0 when nobody knows, as long as the program tells its objects.
    pub total: u64,
    /// How long the work has gone on.
    pub elapsed: Duration,
}
