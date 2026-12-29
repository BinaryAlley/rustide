//! The [`MemoryTrail`] and [`FollowedPlace`] types.

use crate::{collection_outcome::MemorySpan, followed_memory::FollowedPiece};

/// Where the memory of one snapshot was at the next one (MEMPROF-044), as [`FollowedMemory`](crate::FollowedMemory) has found it out.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MemoryTrail {
    /// The pieces that were still there, in the order of where they were at the older snapshot. That is their `place`, and their `origin` is where they went.
    pieces: Vec<FollowedPiece>,
    /// The heap of the older snapshot, in the order of the addresses.
    heap: Vec<MemorySpan>,
}

/// What has become of an address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FollowedPlace {
    /// What was there is here now.
    At(u64),
    /// A collection has freed what was there.
    Freed,
    /// The address was not in the heap that is collected, so that no collection moves or frees what is there.
    Outside,
}

impl MemoryTrail {
    /// Creates the trail of `pieces`, in the order of their `place` at the older snapshot, whose heap was `heap`.
    pub(crate) const fn new(pieces: Vec<FollowedPiece>, heap: Vec<MemorySpan>) -> Self {
        Self { pieces, heap }
    }

    /// Returns what has become of `address` at the older snapshot.
    pub fn place_of(&self, address: u64) -> FollowedPlace {
        let behind = self.pieces.partition_point(|piece| piece.place <= address);
        if let Some(piece) = behind.checked_sub(1).and_then(|place| self.pieces.get(place)) {
            let distance = address.saturating_sub(piece.place);
            if distance < piece.length {
                return FollowedPlace::At(piece.origin.saturating_add(distance));
            }
        }
        let behind = self.heap.partition_point(|span| span.start <= address);
        let is_inside = behind.checked_sub(1).and_then(|place| self.heap.get(place)).is_some_and(|span| address < span.end);
        if is_inside { FollowedPlace::Freed } else { FollowedPlace::Outside }
    }
}
