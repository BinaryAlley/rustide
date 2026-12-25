//! The [`HeapPart`] type.

/// A part of the heap of a .NET program, by which the generation of an object is known (MEMPROF-110).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum HeapPart {
    /// The youngest objects.
    Generation0,
    /// Those that have outlived one collection.
    Generation1,
    /// Those that have outlived more.
    Generation2,
    /// Large objects, which are only collected together with generation 2.
    Large,
    /// Objects that were made so that they never move.
    Pinned,
    /// A part that Rustide does not know, with the number that the runtime gave it.
    Unknown(u8),
}

impl HeapPart {
    /// Returns the part that a runtime numbers `number`.
    pub(crate) const fn from_number(number: u8) -> Self {
        match number {
            0 => Self::Generation0,
            1 => Self::Generation1,
            2 => Self::Generation2,
            3 => Self::Large,
            4 => Self::Pinned,
            _ => Self::Unknown(number),
        }
    }
}
