//! The [`HeapFact`], [`HeapSizes`] and [`EndedCollection`] types.

use std::time::Duration;

/// Something that the runtime of a program tells about the memory that it manages (MEMPROF-023).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeapFact {
    /// How large the parts of the heap are after a garbage collection.
    Measured(HeapSizes),
    /// How large they are by the counters that the runtime sends once a second. They say the same as at the last collection.
    Counted(HeapSizes),
    /// The program has allocated this many bytes since the last time that this was told.
    Allocated(u64),
    /// A garbage collection has ended.
    Ended(EndedCollection),
}

/// How many bytes the parts of the managed heap have.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HeapSizes {
    /// The generations 0, 1 and 2.
    pub generations: [u64; 3],
    /// The large objects.
    pub large: u64,
    /// The objects that were allocated so that they never move. A runtime before .NET 5 has no part for them.
    pub pinned: u64,
}

/// A garbage collection from its start to its end.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EndedCollection {
    /// Which collection of the program it is.
    pub number: u32,
    /// How long it took.
    pub took: Duration,
    /// Whether the program ran on for most of it.
    pub is_background: bool,
}

impl HeapSizes {
    /// The largest size that is believed (MEMPROF-029).
    const MAXIMUM: u64 = 1 << 50;

    /// Returns whether each of the sizes can be true.
    pub(crate) fn is_plausible(self) -> bool {
        self.generations.iter().chain([&self.large, &self.pinned]).all(|size| *size <= Self::MAXIMUM)
    }
}
