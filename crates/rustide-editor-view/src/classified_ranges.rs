//! The [`ClassifiedRanges`] type.

use std::ops::Range;

use rustide_text::{ByteOffset, LineIndex, TextSnapshot};

/// The most bytes of text one request asks the semantic pass to classify outside the lines in view (SYNTAX-008).
///
/// About 1,600 lines of typical code. A file of 100,000 lines then takes some sixty requests, few enough that their
/// round trips cost little, while each answer stays small enough to apply on the user interface thread without
/// delaying a frame, and an edit or a scroll that drops a request under way throws little work away.
pub(crate) const SEMANTIC_PIECE_LENGTH: usize = 64 * 1024;

/// The parts of one version of a document's text that the semantic pass has classified, and what it asks for next
/// (SYNTAX-008).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct ClassifiedRanges {
    /// The classified ranges, in order, neither overlapping nor touching.
    ranges: Vec<Range<ByteOffset>>,
}

impl ClassifiedRanges {
    /// Records `range` as classified, merging it with the classified ranges it overlaps or touches.
    pub(crate) fn add(&mut self, range: Range<ByteOffset>) {
        if range.start >= range.end {
            return;
        }
        let first = self.ranges.partition_point(|classified| classified.end < range.start);
        let last = self.ranges.partition_point(|classified| classified.start <= range.end).max(first);
        let merged = self.ranges.get(first..last).unwrap_or_default();
        let start = merged.first().map_or(range.start, |classified| classified.start.min(range.start));
        let end = merged.last().map_or(range.end, |classified| classified.end.max(range.end));
        self.ranges.splice(first..last, [start..end]);
    }

    /// Returns whether every byte of `within` is classified or inside `pending`, the range of a request under way.
    pub(crate) fn covers(&self, within: &Range<ByteOffset>, pending: Option<&Range<ByteOffset>>) -> bool {
        let mut rest = within.clone();
        while let Some(gap) = self.first_gap_in(&rest) {
            match pending {
                Some(requested) if requested.start <= gap.start && gap.end <= requested.end => rest = gap.end..rest.end,
                Some(_) | None => return false,
            }
        }
        true
    }

    /// Returns the next range of `snapshot` to classify, while `view` is the range of the lines in view: the first
    /// unclassified part of the view, so that it is colored first; otherwise the first unclassified part after the
    /// view, or failing that before it, cut after at most [`SEMANTIC_PIECE_LENGTH`] bytes at the start of a line.
    /// Returns `None` once the whole text is classified.
    pub(crate) fn next_request(&self, view: &Range<ByteOffset>, snapshot: &TextSnapshot) -> Option<Range<ByteOffset>> {
        if let Some(gap) = self.first_gap_in(view) {
            return Some(gap);
        }
        let gap = self.first_gap_in(&(view.end..snapshot.length())).or_else(|| self.first_gap_in(&(ByteOffset::new(0)..view.start)))?;
        let limit = gap.start.get().saturating_add(SEMANTIC_PIECE_LENGTH);
        if limit >= gap.end.get() {
            return Some(gap);
        }
        let next_line = LineIndex::new(snapshot.line_of(ByteOffset::new(limit)).get().saturating_add(1));
        let end = snapshot.line_start(next_line).map_or(gap.end, |line_start| line_start.min(gap.end));
        Some(gap.start..end)
    }

    /// Returns the first part of `within` that is not classified, or `None` when all of it is.
    fn first_gap_in(&self, within: &Range<ByteOffset>) -> Option<Range<ByteOffset>> {
        let index = self.ranges.partition_point(|classified| classified.end <= within.start);
        let (start, next) = match self.ranges.get(index) {
            Some(classified) if classified.start <= within.start => (classified.end, self.ranges.get(index.saturating_add(1))),
            found => (within.start, found),
        };
        let end = next.map_or(within.end, |classified| classified.start.min(within.end));
        (start < end).then_some(start..end)
    }
}

#[cfg(test)]
#[path = "../tests/unit/classified_ranges.rs"]
mod tests;
