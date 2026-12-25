//! The [`SymbolResultPlaces`] type: the places of a results window, which grow while a search runs and follow the edits of their documents.

use std::{ops::Range, sync::Arc};

use parking_lot::Mutex;
use rustide_workspace::{EditLog, SourcePosition};

use crate::{symbol_result_files::SymbolResultFile, symbol_results_rows::SymbolResultEntry};

/// Places that came together, behind those that came before them.
#[derive(Debug, Clone)]
struct PlacesChunk {
    /// The position of the first of them among all places.
    first: usize,
    /// The places.
    entries: Arc<[SymbolResultEntry]>,
}

/// The places of a results window in the order in which they came. A place keeps its position for good, new ones only come behind it.
///
/// A place keeps the lines and columns it came with. Where it is now is worked out when somebody asks ([`Self::span`]), from the edits since, so that typing
/// costs the same however many places there are. A clone shares everything.
#[derive(Debug, Clone, Default)]
pub(crate) struct SymbolResultPlaces {
    /// The places.
    chunks: Arc<Vec<PlacesChunk>>,
    /// How many places there are.
    count: usize,
    /// The edits of the open documents, which all results windows share.
    edits: Arc<Mutex<EditLog>>,
}

impl SymbolResultPlaces {
    /// Creates a list without places, which will follow `edits`.
    pub(crate) fn following(edits: Arc<Mutex<EditLog>>) -> Self {
        Self { edits, ..Self::default() }
    }

    /// Returns a list without places that follows the same edits.
    pub(crate) fn emptied(&self) -> Self {
        Self::following(Arc::clone(&self.edits))
    }

    /// Adds `entries` behind the others.
    pub(crate) fn push(&mut self, entries: Arc<[SymbolResultEntry]>) {
        if entries.is_empty() {
            return;
        }
        let first = self.count;
        self.count = first.saturating_add(entries.len());
        Arc::make_mut(&mut self.chunks).push(PlacesChunk { first, entries });
    }

    /// Returns how many places there are.
    pub(crate) const fn count(&self) -> usize {
        self.count
    }

    /// Returns the place with the position `index`.
    pub(crate) fn get(&self, index: usize) -> Option<&SymbolResultEntry> {
        let chunk = self.chunks.get(self.chunks.partition_point(|chunk| chunk.first <= index).checked_sub(1)?)?;
        chunk.entries.get(index.checked_sub(chunk.first)?)
    }

    /// Returns the places from the position `start` on, each with its position. Chunks before that are passed over without looking at their places.
    pub(crate) fn iter_from(&self, start: usize) -> impl Iterator<Item = (usize, &SymbolResultEntry)> {
        let first_chunk = self.chunks.partition_point(|chunk| chunk.first <= start).saturating_sub(1);
        self.chunks.iter().skip(first_chunk).flat_map(move |chunk| {
            let within = chunk.entries.iter().enumerate().skip(start.saturating_sub(chunk.first));
            within.map(move |(offset, entry)| (chunk.first.saturating_add(offset), entry))
        })
    }

    /// Returns where the name of `entry` begins and ends now, after the edits since it was found (FINDREF-016).
    pub(crate) fn span(&self, entry: &SymbolResultEntry) -> Range<SourcePosition> {
        entry.span_after(&self.edits.lock())
    }

    /// Returns the edits as they are now, for work in the background that asks for many places.
    pub(crate) fn edits(&self) -> EditLog {
        self.edits.lock().clone()
    }

    /// Returns the number that the next edit gets, which a place that is found now is told with.
    pub(crate) fn next_edit(&self) -> u64 {
        self.edits.lock().next_number()
    }

    /// Returns these places with those in `file` moved to where they are before the edit with the number `end` in `edits`, so that the edits before it are not
    /// needed for them any more. It looks at every place, so it is work for the background.
    pub(crate) fn moved_to(&self, end: u64, file: &SymbolResultFile, edits: &EditLog) -> Self {
        let needs_move = |entry: &SymbolResultEntry| entry.file.number == file.number && entry.first_edit.is_some_and(|first| first < end);
        let moved = |chunk: &PlacesChunk| {
            if !chunk.entries.iter().any(needs_move) {
                return chunk.clone();
            }
            let entries = chunk.entries.iter().map(|entry| if needs_move(entry) { entry.moved_to(end, edits) } else { entry.clone() });
            PlacesChunk { first: chunk.first, entries: entries.collect() }
        };
        Self { chunks: Arc::new(self.chunks.iter().map(moved).collect()), count: self.count, edits: Arc::clone(&self.edits) }
    }

    /// Takes over the places of `moved`, which [`Self::moved_to`] made of these before more of them came.
    pub(crate) fn take_moved(&mut self, moved: &Self) {
        let chunks = Arc::make_mut(&mut self.chunks);
        for (chunk, changed) in chunks.iter_mut().zip(moved.chunks.iter()) {
            *chunk = changed.clone();
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/symbol_result_places.rs"]
mod tests;
