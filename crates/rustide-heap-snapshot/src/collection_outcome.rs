//! The [`CollectionOutcome`], [`MovedStretch`] and [`MemorySpan`] types.

use crate::{
    AnalysisProgress, HeapSnapshotError, SnapshotPart,
    memory_room::{collected, push_into, room_for},
    merge_sort::merge_sort,
};

/// By how many bytes a surviving stretch can reach into the next one. A runtime leaves a little room between stretches that it moves, which can be told with
/// the one before it. No object begins there.
const LARGEST_OVERLAP: u64 = 64;

/// A stretch of memory whose objects have survived a collection (MEMPROF-044).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct MovedStretch {
    /// Where it began before the collection.
    pub from: u64,
    /// Where it begins after it, which is the same when it was not moved.
    pub to: u64,
    /// How many bytes it has.
    pub length: u64,
}

/// The addresses from `start` up to `end`, which is not among them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct MemorySpan {
    /// The first address.
    pub(crate) start: u64,
    /// The first address behind them.
    pub(crate) end: u64,
}

/// What a garbage collection has done with the memory of a program, checked and in the order of the addresses (MEMPROF-044).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CollectionOutcome {
    /// What has survived, by where it was. None reaches into another one, neither where it was nor where it is.
    survivors: Vec<MovedStretch>,
    /// Where nothing of before is any more unless it was told as surviving: what was looked at, and where survivors are now. None touches another one.
    cleared: Vec<MemorySpan>,
}

impl MemorySpan {
    /// Returns the `length` addresses from `start` on, or `None` when the memory ends before.
    pub(crate) fn new(start: u64, length: u64) -> Option<Self> {
        start.checked_add(length).map(|end| Self { start, end })
    }
}

impl CollectionOutcome {
    /// Creates the outcome of a collection that has looked at `looked_at`, each the start and the length of a stretch, and left `survivors`. Both can be in any
    /// order. Survivors can lie outside of what was looked at.
    ///
    /// # Errors
    ///
    /// Returns [`HeapSnapshotError::Contradiction`] when a stretch goes past the end of the memory or two survivors were or are at the same place,
    /// [`HeapSnapshotError::Canceled`] and [`HeapSnapshotError::OutOfMemory`].
    pub fn new(looked_at: &[(u64, u64)], survivors: Vec<MovedStretch>, progress: &AnalysisProgress) -> Result<Self, HeapSnapshotError> {
        for (place, stretch) in survivors.iter().enumerate() {
            if MemorySpan::new(stretch.from, stretch.length).is_none() || MemorySpan::new(stretch.to, stretch.length).is_none() {
                return Err(contradiction(place));
            }
        }
        // Once by where they are now, and then by where they were, which is the order that stays.
        let survivors = in_other_direction(apart(merge_sort(in_other_direction(survivors), progress)?)?);
        let survivors = apart(merge_sort(survivors, progress)?)?;
        let mut cleared = room_for(looked_at.len().saturating_add(survivors.len()))?;
        for (place, (start, length)) in looked_at.iter().enumerate() {
            cleared.push(MemorySpan::new(*start, *length).ok_or_else(|| contradiction(place))?);
        }
        cleared.extend(survivors.iter().map(MovedStretch::span_after));
        cleared.retain(|span| span.start < span.end);
        Ok(Self { survivors, cleared: joined(merge_sort(cleared, progress)?)? })
    }

    /// Returns what has survived, by where it was.
    pub(crate) fn survivors(&self) -> &[MovedStretch] {
        &self.survivors
    }

    /// Returns where nothing of before is any more unless it has survived.
    pub(crate) fn cleared(&self) -> &[MemorySpan] {
        &self.cleared
    }
}

impl MovedStretch {
    /// Returns where it was.
    pub(crate) const fn span_before(&self) -> MemorySpan {
        MemorySpan { start: self.from, end: self.from.saturating_add(self.length) }
    }

    /// Returns where it is.
    pub(crate) const fn span_after(&self) -> MemorySpan {
        MemorySpan { start: self.to, end: self.to.saturating_add(self.length) }
    }
}

/// Returns `survivors` as if each had gone back to where it was.
fn in_other_direction(mut survivors: Vec<MovedStretch>) -> Vec<MovedStretch> {
    for stretch in &mut survivors {
        (stretch.from, stretch.to) = (stretch.to, stretch.from);
    }
    survivors
}

/// Returns `survivors`, which are in the order of where they were, so that each ends where the next one began. Those without a byte are left out.
fn apart(mut survivors: Vec<MovedStretch>) -> Result<Vec<MovedStretch>, HeapSnapshotError> {
    survivors.retain(|stretch| stretch.length > 0);
    let mut next_start = u64::MAX;
    for (place, stretch) in survivors.iter_mut().enumerate().rev() {
        let overlap = stretch.span_before().end.saturating_sub(next_start);
        if overlap > LARGEST_OVERLAP || overlap >= stretch.length {
            return Err(contradiction(place));
        }
        stretch.length = stretch.length.saturating_sub(overlap);
        next_start = stretch.from;
    }
    Ok(survivors)
}

/// Returns `spans`, which are in their order, with those as one that touch or reach into each other.
fn joined(spans: Vec<MemorySpan>) -> Result<Vec<MemorySpan>, HeapSnapshotError> {
    let mut joined: Vec<MemorySpan> = Vec::new();
    for span in spans {
        match joined.last_mut() {
            Some(last) if span.start <= last.end => last.end = last.end.max(span.end),
            Some(_) | None => push_into(&mut joined, span)?,
        }
    }
    let count = joined.len();
    // Most often there are very few, and the outcome can wait for a while.
    collected(joined.into_iter(), count)
}

/// Returns that the survivor at `place` cannot be.
const fn contradiction(place: usize) -> HeapSnapshotError {
    HeapSnapshotError::Contradiction { part: SnapshotPart::Survivors, place }
}

#[cfg(test)]
#[path = "../tests/unit/collection_outcome.rs"]
mod tests;
