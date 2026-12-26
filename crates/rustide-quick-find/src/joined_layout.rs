//! The [`JoinedLayout`] and [`TextPlace`] types.

use std::ops::Range;

use rustide_text::{ByteOffset, ComparedSide, LineIndex, TextComparison, TextEdit};
use rustide_text_search::SearchedParts;

use crate::document_search::SeenText;

/// A place in the text that is searched, which is the right one of a comparison, or in a removed line that is shown in it (COMPARE-053).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct TextPlace {
    /// The text that it is in: the left one for a removed line, and otherwise the right one.
    pub(crate) side: ComparedSide,
    /// Where it is there.
    pub(crate) offset: ByteOffset,
}

impl From<ByteOffset> for TextPlace {
    fn from(offset: ByteOffset) -> Self {
        Self { side: ComparedSide::Right, offset }
    }
}

/// Where the lines of both texts of a comparison are in the one text that is seen when they are in one editor: in a difference the removed lines come first,
/// and an equal line is there once, as that of the right text.
///
/// Making it takes a time that grows with the texts, so it is done off the user interface thread. Looking up a place is quick.
#[derive(Debug)]
pub(crate) struct JoinedLayout {
    /// The pieces of both texts from the top to the bottom. Each has at least one line.
    pieces: Vec<Piece>,
    /// The indexes of the pieces of the left text and of those of the right one.
    of_sides: [Vec<usize>; 2],
}

/// To which side of a border between two pieces a place belongs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Border {
    /// To the piece above, as the end of something does.
    Above,
    /// To the piece below, as the start of something does.
    Below,
}

/// Lines of one text that are seen without one of the other text between them.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Piece {
    /// Where it begins in the joined text.
    start: usize,
    /// Which text it is of.
    side: ComparedSide,
    /// Where it is there.
    range: Range<usize>,
}

impl JoinedLayout {
    /// Puts the texts of `comparison` together, and returns the layout with the joined text.
    pub(crate) fn new(comparison: &TextComparison) -> (Self, String) {
        let (mut layout, mut text) = (Self { pieces: Vec::new(), of_sides: [Vec::new(), Vec::new()] }, String::new());
        let mut next_line = LineIndex::new(0);
        for difference in (0..comparison.difference_count()).filter_map(|index| comparison.difference(index)) {
            if difference.left_lines.start < difference.left_lines.end {
                let first_added = difference.right_lines.start;
                layout.push(comparison, (ComparedSide::Right, next_line..first_added), &mut text);
                layout.push(comparison, (ComparedSide::Left, difference.left_lines), &mut text);
                next_line = first_added;
            }
        }
        let line_count = comparison.text(ComparedSide::Right).line_count();
        layout.push(comparison, (ComparedSide::Right, next_line..LineIndex::new(line_count)), &mut text);
        (layout, text)
    }

    /// Returns where a search that goes down from `place` begins in the joined text.
    pub(crate) fn start_at(&self, place: TextPlace) -> ByteOffset {
        self.joined(place, Border::Below)
    }

    /// Returns where a search begins that goes down from the end of something at `place`. Removed lines right below it are not left out.
    pub(crate) fn start_behind(&self, place: TextPlace) -> ByteOffset {
        self.joined(place, Border::Above)
    }

    /// Returns what is selected in `seen`.
    pub(crate) fn selection(&self, seen: &SeenText) -> Range<ByteOffset> {
        let of_right = self.joined_range(&seen.selected);
        let Some(removed) = seen.selected_removed() else { return of_right };
        let place = |offset| TextPlace { side: ComparedSide::Left, offset };
        if removed.is_empty() {
            let caret = self.joined(place(removed.start), Border::Below);
            return caret..caret;
        }
        // The equal lines that the left text has in its selection are those of the right one here.
        let [left, _] = &self.of_sides;
        let is_above = |index: &usize| self.pieces.get(*index).is_some_and(|piece| piece.range.end <= removed.start.get());
        let first = left.get(left.partition_point(is_above)).and_then(|index| self.pieces.get(*index));
        let start = first.map_or(removed.start, |piece| removed.start.max(ByteOffset::new(piece.range.start)));
        let of_left = self.joined(place(start), Border::Below)..self.joined(place(removed.end), Border::Above);
        if seen.selected.is_empty() { of_left } else { of_left.start.min(of_right.start)..of_left.end.max(of_right.end) }
    }

    /// Returns `parts` of the right text with the removed lines inside them.
    pub(crate) fn parts(&self, parts: &SearchedParts) -> SearchedParts {
        SearchedParts::new(parts.ranges().iter().map(|part| self.joined_range(part)))
    }

    /// Returns `range` of the right text with the removed lines inside it and right beside it.
    pub(crate) fn with_neighbors(&self, range: &Range<ByteOffset>) -> Range<ByteOffset> {
        self.joined(range.start.into(), Border::Above)..self.joined(range.end.into(), Border::Below)
    }

    /// Returns where `range` of the joined text begins and ends in the texts.
    pub(crate) fn ends_of(&self, range: &Range<ByteOffset>) -> [TextPlace; 2] {
        [self.place_at(range.start, Border::Below), self.place_at(range.end, end_border(range))]
    }

    /// Returns whether `range` of the joined text is all in the right text, with nothing of a removed line in it, so that it can be replaced.
    pub(crate) fn can_replace(&self, range: &Range<ByteOffset>) -> bool {
        let [start, end] = self.ends_of(range);
        // A line break that only the joined text has cannot be replaced either.
        let length = |start_offset: ByteOffset, end_offset: ByteOffset| end_offset.get().saturating_sub(start_offset.get());
        start.side == ComparedSide::Right && end.side == ComparedSide::Right && length(start.offset, end.offset) == length(range.start, range.end)
    }

    /// Returns `edit` of the joined text as one of the right text, or `None` when something of a removed line is in what it replaces.
    pub(crate) fn edit_of_right(&self, edit: TextEdit) -> Option<TextEdit> {
        let [start, end] = self.ends_of(&edit.range);
        self.can_replace(&edit.range).then_some(TextEdit { range: start.offset..end.offset, ..edit })
    }

    /// Returns what `range` of the joined text has of each text, from the top to the bottom.
    pub(crate) fn pieces_of(&self, range: &Range<ByteOffset>) -> impl Iterator<Item = (ComparedSide, Range<ByteOffset>)> {
        let (start, end) = (range.start.get(), range.end.get());
        let is_empty = range.is_empty();
        let first = self.index_at(range.start, Border::Below);
        let touched = self.pieces.iter().skip(first).enumerate().take_while(move |(index, piece)| *index == 0 || piece.start < end);
        let in_text = touched.map(move |(_, piece)| {
            let within = |offset: usize| ByteOffset::new(piece.range.start.saturating_add(offset.saturating_sub(piece.start)).min(piece.range.end));
            (piece.side, within(start)..within(end))
        });
        in_text.filter(move |(_, part)| is_empty || !part.is_empty())
    }

    /// Adds `lines` of the text on `side`, if there are any. What is above them ends with a line break then, also when its text has none there.
    fn push(&mut self, comparison: &TextComparison, (side, lines): (ComparedSide, Range<LineIndex>), text: &mut String) {
        if lines.start >= lines.end {
            return;
        }
        if !self.pieces.is_empty() && !text.ends_with(['\n', '\r']) {
            text.push('\n');
        }
        let snapshot = comparison.text(side);
        let start_of = |line| snapshot.line_start(line).unwrap_or_else(|| snapshot.length());
        let range = start_of(lines.start)..start_of(lines.end);
        let piece = Piece { start: text.len(), side, range: range.start.get()..range.end.get() };
        text.push_str(&snapshot.text_in(range).unwrap_or_default());
        let [left, right] = &mut self.of_sides;
        let indexes = if side == ComparedSide::Left { left } else { right };
        indexes.push(self.pieces.len());
        self.pieces.push(piece);
    }

    /// Returns where `place` is in the joined text. One that is not seen, in an equal line of the left text, is at the end of the removed lines above it.
    fn joined(&self, place: TextPlace, border: Border) -> ByteOffset {
        let [left, right] = &self.of_sides;
        let indexes = if place.side == ComparedSide::Left { left } else { right };
        let offset = place.offset.get();
        let is_before = |index: &usize| self.pieces.get(*index).is_some_and(|piece| border.has_begun(piece.range.start, offset));
        let last = indexes.partition_point(is_before).saturating_sub(1);
        indexes.get(last).and_then(|index| self.pieces.get(*index)).map_or_default(|piece| {
            let distance = offset.clamp(piece.range.start, piece.range.end).saturating_sub(piece.range.start);
            ByteOffset::new(piece.start.saturating_add(distance))
        })
    }

    /// Returns where `range` of the right text is in the joined text.
    fn joined_range(&self, range: &Range<ByteOffset>) -> Range<ByteOffset> {
        self.joined(range.start.into(), Border::Below)..self.joined(range.end.into(), end_border(range))
    }

    /// Returns the place in one of the texts that is at `offset` of the joined text.
    fn place_at(&self, offset: ByteOffset, border: Border) -> TextPlace {
        self.pieces.get(self.index_at(offset, border)).map_or_else(
            || offset.into(),
            |piece| {
                let inside = piece.range.start.saturating_add(offset.get().saturating_sub(piece.start)).min(piece.range.end);
                TextPlace { side: piece.side, offset: ByteOffset::new(inside) }
            },
        )
    }

    /// Returns the index of the piece that `offset` of the joined text is in.
    fn index_at(&self, offset: ByteOffset, border: Border) -> usize {
        self.pieces.partition_point(|piece| border.has_begun(piece.start, offset.get())).saturating_sub(1)
    }
}

impl Border {
    /// Returns whether a piece that begins at `start` has begun at `offset`, when a place at a border belongs to this side.
    const fn has_begun(self, start: usize, offset: usize) -> bool {
        match self {
            Self::Above => start < offset,
            Self::Below => start <= offset,
        }
    }
}

/// Returns the side of a border that the end of `range` belongs to. An empty range is one place, so both its ends belong to the same.
fn end_border(range: &Range<ByteOffset>) -> Border {
    if range.is_empty() { Border::Below } else { Border::Above }
}

#[cfg(test)]
#[path = "../tests/unit/joined_layout.rs"]
mod tests;
