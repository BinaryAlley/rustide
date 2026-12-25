//! The [`HeapSnapshotError`] type.

use crate::SnapshotPart;

/// Why the arrays of a snapshot were refused, or why a step on them gave no result.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HeapSnapshotError {
    /// Somebody canceled the step.
    #[error("the step was canceled")]
    Canceled,
    /// The operating system did not give the memory that the step needs (MEMPROF-125).
    #[error("there is no memory for {bytes} bytes")]
    OutOfMemory {
        /// How many bytes were asked for.
        bytes: u64,
    },
    /// An array is longer or shorter than those that it belongs to.
    #[error("there are {actual} entries of the {part} where {expected} belong")]
    LengthMismatch {
        /// What the array is about.
        part: SnapshotPart,
        /// How many entries it has to have.
        expected: usize,
        /// How many it has.
        actual: usize,
    },
    /// There is more of something than a snapshot may have (MEMPROF-124).
    #[error("the {part} are {count}, more than the limit of {limit}")]
    TooMany {
        /// What there is too much of.
        part: SnapshotPart,
        /// How many there may be.
        limit: u64,
        /// How many there are.
        count: u64,
    },
    /// The entries of an array do not rise as they have to.
    #[error("the {part} do not rise at place {place}")]
    NotRising {
        /// What the array is about.
        part: SnapshotPart,
        /// The first place that is wrong.
        place: usize,
    },
    /// An array names an object or a type that is not there.
    #[error("the {part} name number {number} at place {place}, but there are only {count}")]
    OutOfRange {
        /// What the array is about.
        part: SnapshotPart,
        /// The first place that is wrong.
        place: usize,
        /// The number that it names.
        number: u32,
        /// How many objects or types there are.
        count: usize,
    },
    /// An array says something else than the ones that it belongs to.
    #[error("the {part} contradict the rest of the snapshot at place {place}")]
    Contradiction {
        /// What the array is about.
        part: SnapshotPart,
        /// The first place that is wrong.
        place: usize,
    },
}

#[cfg(test)]
#[path = "../tests/unit/error.rs"]
mod tests;
