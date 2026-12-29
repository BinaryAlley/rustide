//! The [`FollowedMemory`] type.

use crate::{
    AnalysisProgress, CollectionOutcome, HeapSnapshotError, HeapStretches, MemoryTrail, SnapshotPart,
    collection_outcome::{MemorySpan, MovedStretch},
    memory_room::{collected, push_into},
    merge_sort::merge_sort,
    numbers::to_count,
};

/// Follows the memory of a program through its garbage collections, from a snapshot on (MEMPROF-044).
///
/// It knows for every piece of the heap of that snapshot where it is now, or that a collection has freed it. How much it takes depends on how much the
/// collections have cut the heap into pieces, and not on the number of the objects or of the collections.
#[derive(Debug, Clone)]
pub struct FollowedMemory {
    /// The pieces that are still there, in the order of where they are now. None reaches into another one.
    pieces: Vec<FollowedPiece>,
    /// The heap of the snapshot, in the order of the addresses.
    heap: Vec<MemorySpan>,
    /// How many pieces there can be.
    maximum_pieces: usize,
}

/// A piece of memory that has not been cut since the snapshot.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct FollowedPiece {
    /// Where it begins now.
    pub(crate) place: u64,
    /// Where it began at the snapshot.
    pub(crate) origin: u64,
    /// How many bytes it has.
    pub(crate) length: u64,
}

impl FollowedMemory {
    /// How many pieces are followed at most from one snapshot on (MEMPROF-124).
    pub const MAXIMUM_PIECES: usize = 16_000_000;

    /// Begins to follow the memory in `stretches`, the heap of a snapshot, with at most `maximum_pieces` pieces.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::OutOfMemory`] when there is too little memory.
    pub fn new(stretches: &HeapStretches, maximum_pieces: usize) -> Result<Self, HeapSnapshotError> {
        let known = stretches.as_slice();
        let pieces = known.iter().map(|stretch| FollowedPiece { place: stretch.start, origin: stretch.start, length: stretch.length });
        let heap = known.iter().map(|stretch| MemorySpan { start: stretch.start, end: stretch.start.saturating_add(stretch.length) });
        Ok(Self { pieces: collected(pieces, known.len())?, heap: collected(heap, known.len())?, maximum_pieces })
    }

    /// Follows the memory through a collection that comes after all those before.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::TooMany`] when the heap is in too many pieces, [`HeapSnapshotError::Canceled`] and [`HeapSnapshotError::OutOfMemory`]. The
    /// memory cannot be followed any more then.
    pub fn follow(&mut self, outcome: &CollectionOutcome, progress: &AnalysisProgress) -> Result<(), HeapSnapshotError> {
        // Most collections look only at objects that are younger than the snapshot.
        if !self.is_touched_by(outcome) {
            return Ok(());
        }
        let mut meter = progress.begin(self.pieces.len())?;
        let (mut pieces, mut cleared) = (Vec::new(), outcome.cleared());
        let mut survivors = outcome.survivors();
        for piece in &self.pieces {
            let end = piece.span().end;
            let mut cursor = piece.place;
            while let Some(next) = survivors.first().filter(|next| next.from < end) {
                let survivor = next.span_before();
                if survivor.start > cursor {
                    piece.keep_uncleared(MemorySpan { start: cursor, end: survivor.start }, &mut cleared, &mut pieces)?;
                }
                let part = MemorySpan { start: survivor.start.max(cursor), end: survivor.end.min(end) };
                if part.start < part.end {
                    let moved = FollowedPiece { place: next.to.saturating_add(part.start.saturating_sub(next.from)), ..piece.part(part) };
                    push_into(&mut pieces, moved)?;
                }
                cursor = cursor.max(part.end);
                if survivor.end > end {
                    // The next piece can be in the rest of it.
                    break;
                }
                survivors = survivors.split_first().map_or(&[], |(_, rest)| rest);
            }
            piece.keep_uncleared(MemorySpan { start: cursor, end }, &mut cleared, &mut pieces)?;
            // Joining makes them fewer, but not without the memory for all of them.
            self.check_count(pieces.len() / 2)?;
            meter.advance(1)?;
        }
        meter.finish();
        self.pieces = joined(merge_sort(pieces, progress)?);
        self.check_count(self.pieces.len())
    }

    /// Returns how many pieces are still there.
    pub const fn piece_count(&self) -> usize {
        self.pieces.len()
    }

    /// Ends the following, and returns where everything went.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::Canceled`] and [`HeapSnapshotError::OutOfMemory`].
    pub fn into_trail(self, progress: &AnalysisProgress) -> Result<MemoryTrail, HeapSnapshotError> {
        let mut pieces = self.pieces;
        // The order is that of the first field, so each piece is turned around to be put in the order of the origins.
        for piece in &mut pieces {
            (piece.place, piece.origin) = (piece.origin, piece.place);
        }
        Ok(MemoryTrail::new(merge_sort(pieces, progress)?, self.heap))
    }

    /// Returns whether `outcome` changes anything for the pieces.
    fn is_touched_by(&self, outcome: &CollectionOutcome) -> bool {
        outcome.cleared().iter().copied().chain(outcome.survivors().iter().map(MovedStretch::span_before)).any(|span| {
            let behind = self.pieces.partition_point(|piece| piece.place < span.end);
            behind.checked_sub(1).and_then(|place| self.pieces.get(place)).is_some_and(|piece| piece.span().end > span.start)
        })
    }

    /// Checks that `count` pieces are not too many.
    fn check_count(&self, count: usize) -> Result<(), HeapSnapshotError> {
        if count > self.maximum_pieces {
            return Err(HeapSnapshotError::TooMany { part: SnapshotPart::Survivors, limit: to_count(self.maximum_pieces), count: to_count(count) });
        }
        Ok(())
    }
}

impl FollowedPiece {
    /// Returns where it is now.
    const fn span(&self) -> MemorySpan {
        MemorySpan { start: self.place, end: self.place.saturating_add(self.length) }
    }

    /// Returns the part of it that is in `span` now, which is inside of it.
    const fn part(&self, span: MemorySpan) -> Self {
        let distance = span.start.saturating_sub(self.place);
        Self { place: span.start, origin: self.origin.saturating_add(distance), length: span.end.saturating_sub(span.start) }
    }

    /// Adds the parts of `span`, which is inside of it, that are not in `cleared` to `pieces`. Takes away from `cleared` what lies before the span, because
    /// nobody asks for anything before it any more.
    fn keep_uncleared(&self, span: MemorySpan, cleared: &mut &[MemorySpan], pieces: &mut Vec<Self>) -> Result<(), HeapSnapshotError> {
        let mut start = span.start;
        while start < span.end {
            match cleared.split_first() {
                Some((first, rest)) if first.end <= start => *cleared = rest,
                Some((first, _)) if first.start < span.end => {
                    if first.start > start {
                        push_into(pieces, self.part(MemorySpan { start, end: first.start }))?;
                    }
                    start = first.end;
                }
                Some(_) | None => {
                    push_into(pieces, self.part(MemorySpan { start, end: span.end }))?;
                    start = span.end;
                }
            }
        }
        Ok(())
    }
}

/// Returns `pieces`, which are in their order, with those as one that lie behind each other now as they did at the snapshot.
fn joined(mut pieces: Vec<FollowedPiece>) -> Vec<FollowedPiece> {
    pieces.dedup_by(|next, last| {
        let is_continued = last.span().end == next.place && last.origin.saturating_add(last.length) == next.origin;
        if is_continued {
            last.length = last.length.saturating_add(next.length);
        }
        is_continued
    });
    pieces.shrink_to_fit();
    pieces
}

#[cfg(test)]
#[path = "../tests/unit/followed_memory.rs"]
mod tests;
