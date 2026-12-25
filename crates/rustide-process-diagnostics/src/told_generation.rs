//! The [`ToldGeneration`] type.

use crate::{HeapPart, ObjectAddress};

/// A stretch of addresses that belongs to one part of the heap, as it was after the collection of a heap snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ToldGeneration {
    /// The part.
    pub part: HeapPart,
    /// The first address.
    pub start: ObjectAddress,
    /// How many bytes from there on have objects.
    pub length: u64,
}
