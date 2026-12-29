//! The [`HeapStretches`], [`HeapStretch`] and [`HeapGeneration`] types.

/// A part of the heap by the age or the kind of its objects (MEMPROF-077).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HeapGeneration {
    /// The youngest objects.
    Generation0,
    /// Those that have outlived one collection.
    Generation1,
    /// Those that have outlived more.
    Generation2,
    /// Large objects.
    Large,
    /// Objects that were made so that they never move.
    Pinned,
    /// Everything outside of the parts that are known.
    Other,
}

/// A stretch of addresses that belongs to one part of the heap.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct HeapStretch {
    /// The first address.
    pub start: u64,
    /// How many bytes it has.
    pub length: u64,
    /// The part.
    pub generation: HeapGeneration,
}

/// The stretches of the heap in the order of their addresses. The default has none.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HeapStretches(Vec<HeapStretch>);

impl HeapGeneration {
    /// Every part, in the order in which they are listed.
    pub const ALL: [Self; 6] = [Self::Generation0, Self::Generation1, Self::Generation2, Self::Large, Self::Pinned, Self::Other];

    /// Returns its place in [`Self::ALL`].
    pub const fn place(self) -> usize {
        match self {
            Self::Generation0 => 0,
            Self::Generation1 => 1,
            Self::Generation2 => 2,
            Self::Large => 3,
            Self::Pinned => 4,
            Self::Other => 5,
        }
    }
}

impl HeapStretches {
    /// Creates the stretches from `stretches` in any order. Nothing that a runtime tells is believed (MEMPROF-124): one without a byte is left out, and one
    /// that reaches into the next one ends where that begins.
    pub fn new(mut stretches: Vec<HeapStretch>) -> Self {
        stretches.retain(|stretch| stretch.length > 0);
        stretches.sort_by_key(|stretch| stretch.start);
        let mut next_start = u64::MAX;
        for stretch in stretches.iter_mut().rev() {
            stretch.length = stretch.length.min(next_start.saturating_sub(stretch.start));
            next_start = stretch.start;
        }
        stretches.retain(|stretch| stretch.length > 0);
        Self(stretches)
    }

    /// Returns the stretches in the order of their addresses. None reaches into another.
    pub fn as_slice(&self) -> &[HeapStretch] {
        &self.0
    }

    /// Returns the place in [`Self::as_slice`] of the stretch that `address` is in.
    pub fn place_of(&self, address: u64) -> Option<usize> {
        let place = self.0.partition_point(|stretch| stretch.start <= address).checked_sub(1)?;
        self.0.get(place).filter(|stretch| address.saturating_sub(stretch.start) < stretch.length).map(|_| place)
    }

    /// Returns the part of the heap that `address` is in.
    pub fn generation_of(&self, address: u64) -> HeapGeneration {
        self.place_of(address).and_then(|place| self.0.get(place)).map_or(HeapGeneration::Other, |stretch| stretch.generation)
    }
}

#[cfg(test)]
#[path = "../tests/unit/heap_stretches.rs"]
mod tests;
