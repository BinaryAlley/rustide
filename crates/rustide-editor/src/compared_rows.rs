//! The [`ComparedRows`] type.

use std::sync::Arc;

use rustide_text::{ComparedRow, ComparedSide, LineIndex, TextBuffer, TextComparison};

use crate::{DisplayRow, RowGap};

/// How the rows of two compared texts are arranged (COMPARE-052).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum RowArrangement {
    /// The texts are beside each other, and lines that belong together are level.
    #[default]
    Beside,
    /// The texts are one below the other where they differ, the lines of the left one first, and share the rows of the equal lines (COMPARE-053).
    Joined,
    /// One text is shown without the other, so that its rows follow each other without room between them (COMPARE-054).
    Alone,
}

/// How the rows of one of two compared texts are placed ([`RowArrangement`]). Beside each other, lines that belong together are level and both texts equally
/// high: where the other text has a line
/// that this one lacks, there is room of the height of a row (COMPARE-033), and where it has a hint above a line or a gap below one, room of the same height
/// (COMPARE-037).
///
/// No list of that room is kept. Everything is looked up in the comparison, in a time logarithmic in the number of its differences, and an edit moves the
/// comparison along at the cost of that edit (COMPARE-111).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ComparedRows {
    /// The comparison, for both texts as they are now.
    comparison: TextComparison,
    /// Which of the texts it is.
    side: ComparedSide,
    /// How the rows of both texts are arranged.
    arrangement: RowArrangement,
    /// The rows of the other text that have a hint above them, in order. The rows of a compared text are its lines.
    hints_beside: Arc<[DisplayRow]>,
    /// The gap between two rows of the other text, if it has one.
    gap_beside: Option<RowGap>,
}

impl ComparedRows {
    /// Returns the rows of the text on `side` of `comparison`, beside those of the other text.
    pub fn new(comparison: TextComparison, side: ComparedSide) -> Self {
        Self { comparison, side, arrangement: RowArrangement::default(), hints_beside: Arc::default(), gap_beside: None }
    }

    /// Returns these rows with room beside the hints above `rows` of the other text, which are in order. Only one of two compared texts has hints.
    #[must_use]
    pub fn with_hints_beside(self, rows: Arc<[DisplayRow]>) -> Self {
        Self { hints_beside: rows, ..self }
    }

    /// Returns these rows with room beside `gap` of the other text. Only one of two compared texts has a gap.
    #[must_use]
    pub fn with_gap_beside(self, gap: Option<RowGap>) -> Self {
        Self { gap_beside: gap, ..self }
    }

    /// Returns these rows arranged as `arrangement` says.
    #[must_use]
    pub fn with_arrangement(self, arrangement: RowArrangement) -> Self {
        Self { arrangement, ..self }
    }

    /// Returns the rows of the text on `side` in the same comparison and arrangement, without room beside what the other text has between its lines.
    #[must_use]
    pub fn on_side(self, side: ComparedSide) -> Self {
        Self { side, hints_beside: Arc::default(), gap_beside: None, ..self }
    }

    /// Returns how the rows of both texts are arranged.
    pub const fn arrangement(&self) -> RowArrangement {
        self.arrangement
    }

    /// Returns the comparison.
    pub const fn comparison(&self) -> &TextComparison {
        &self.comparison
    }

    /// Returns which of the texts it is.
    pub const fn side(&self) -> ComparedSide {
        self.side
    }

    /// Returns the rows for the text of `buffer`, which came from this one by edits, or `None` when it cannot be told how.
    pub(crate) fn mapped(&self, buffer: &TextBuffer) -> Option<Self> {
        Some(Self { comparison: self.comparison.mapped(self.side, buffer)?, ..self.clone() })
    }

    /// Returns how many rows both texts have together, or this one when it is alone.
    pub(crate) fn row_count(&self) -> usize {
        match self.arrangement {
            RowArrangement::Beside => self.comparison.row_count(),
            RowArrangement::Joined => self.comparison.joined_row_count(),
            RowArrangement::Alone => self.comparison.text(self.side).line_count(),
        }
    }

    /// Returns the row of the comparison that `row` of this text is in. Rows past the end go on below the last one.
    pub(crate) fn place_of(&self, row: DisplayRow) -> usize {
        self.place_on(self.side, row)
    }

    /// Returns the row of this text that is in the row `place` of the comparison: the one above it where this text has none, or the first one when there is
    /// none above it either.
    pub(crate) fn row_at(&self, place: usize) -> DisplayRow {
        let line_count = self.comparison.text(self.side).line_count();
        let Some(compared) = self.row(place) else {
            return DisplayRow::new(line_count.saturating_add(place.saturating_sub(self.row_count())));
        };
        let line = self.line_in(compared).map_or_else(|| self.rows_above(place, line_count).saturating_sub(1), LineIndex::get);
        DisplayRow::new(line)
    }

    /// Returns whether the row `place` of the comparison has a line of the other text and none of this one.
    pub(crate) fn is_filler(&self, place: usize) -> bool {
        self.row(place).is_some_and(|compared| self.line_in(compared).is_none())
    }

    /// Returns how many hints the other text has.
    pub(crate) fn beside_count(&self) -> usize {
        if self.arrangement == RowArrangement::Alone { 0 } else { self.hints_beside.len() }
    }

    /// Returns the row of the comparison that the hint number `index` of the other text stands above.
    pub(crate) fn place_beside(&self, index: usize) -> Option<usize> {
        self.hints_beside.get(index).map(|row| self.place_on(self.side.other(), *row))
    }

    /// Returns how many hints of the other text stand above the row `place` of the comparison, its own one included.
    pub(crate) fn hints_beside_above(&self, place: usize) -> usize {
        if self.arrangement == RowArrangement::Alone {
            return 0;
        }
        let other = self.side.other();
        self.hints_beside.partition_point(|row| self.place_on(other, *row) <= place)
    }

    /// Returns the row of the comparison that the gap stands below, `own` one of this text or that of the other one, with how many rows high it is.
    pub(crate) fn place_of_gap(&self, own: Option<RowGap>) -> Option<(usize, usize)> {
        let of_this = own.map(|gap| (self.place_of(gap.row), gap.rows));
        let beside = self.gap_beside.filter(|_| self.arrangement != RowArrangement::Alone);
        of_this.or_else(|| beside.map(|gap| (self.place_on(self.side.other(), gap.row), gap.rows)))
    }

    /// Returns the row of the comparison that `row` of the text on `side` is in.
    fn place_on(&self, side: ComparedSide, row: DisplayRow) -> usize {
        let line = LineIndex::new(row.get());
        let place = match self.arrangement {
            RowArrangement::Beside => self.comparison.row_of(side, line),
            RowArrangement::Joined => self.comparison.joined_row_of(side, line),
            RowArrangement::Alone => return row.get(),
        };
        place.unwrap_or_else(|| self.row_count().saturating_add(row.get().saturating_sub(self.comparison.text(side).line_count())))
    }

    /// Returns the lines in the row `place`, or `None` past the last one.
    pub(crate) fn row(&self, place: usize) -> Option<ComparedRow> {
        match self.arrangement {
            RowArrangement::Beside => self.comparison.row(place),
            RowArrangement::Joined => self.comparison.joined_row(place),
            RowArrangement::Alone => {
                let line = (place < self.row_count()).then(|| LineIndex::new(place));
                line.map(|line| ComparedRow { left: Some(line), right: Some(line), is_equal: !self.comparison.is_changed(self.side, line) })
            }
        }
    }

    /// Returns the line that this text has in `compared`.
    const fn line_in(&self, compared: ComparedRow) -> Option<LineIndex> {
        match self.side {
            ComparedSide::Left => compared.left,
            ComparedSide::Right => compared.right,
        }
    }

    /// Returns how many of the `line_count` rows of this text are above the row `place` of the comparison.
    fn rows_above(&self, place: usize, line_count: usize) -> usize {
        let (mut first, mut end) = (0, line_count);
        while first < end {
            let middle = usize::midpoint(first, end);
            if self.place_of(DisplayRow::new(middle)) < place { first = middle.saturating_add(1) } else { end = middle }
        }
        first
    }
}

#[cfg(test)]
#[path = "../tests/unit/compared_rows.rs"]
mod tests;
