//! The [`ComparedRows`] type.

use std::sync::Arc;

use rustide_text::{ComparedRow, ComparedSide, ComparisonOrder, ComparisonSummary, FoldedLines, LineIndex, TextBuffer, TextComparison};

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
/// With a summary the equal lines far from what differs are folded to one row in both texts (COMPARE-055), and all rows here are those that are left.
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
    /// The rows of the other text that have a hint above them, in order.
    hints_beside: Arc<[DisplayRow]>,
    /// The gap between two rows of the other text, if it has one.
    gap_beside: Option<RowGap>,
    /// Which equal lines are folded, while only what differs is shown.
    summary: Option<ComparisonSummary>,
}

impl ComparedRows {
    /// Returns the rows of the text on `side` of `comparison`, beside those of the other text.
    pub fn new(comparison: TextComparison, side: ComparedSide) -> Self {
        Self { comparison, side, arrangement: RowArrangement::default(), hints_beside: Arc::default(), gap_beside: None, summary: None }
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

    /// Returns these rows with the equal lines folded as `summary` says, or with all of them shown. It has to be of this comparison
    /// ([`ComparisonSummary::for_comparison`]).
    #[must_use]
    pub fn with_summary(self, summary: Option<ComparisonSummary>) -> Self {
        Self { summary, ..self }
    }

    /// Returns which equal lines are folded, while only what differs is shown.
    pub const fn summary(&self) -> Option<&ComparisonSummary> {
        self.summary.as_ref()
    }

    /// Returns the folded lines that `line` of this text is one of, if it is.
    pub fn folded_at(&self, line: LineIndex) -> Option<FoldedLines> {
        self.summary.as_ref()?.folded_at(&self.comparison, self.side, line)
    }

    /// Returns these rows with the folded lines shown that `line` of this text is one of, or `None` when it is not folded.
    pub fn with_shown_line(&self, line: LineIndex) -> Option<Self> {
        let summary = self.summary.as_ref()?.opened_at(&self.comparison, self.side, line)?;
        Some(self.clone().with_summary(Some(summary)))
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
        let comparison = self.comparison.mapped(self.side, buffer)?;
        let summary = self.summary.as_ref().map(|summary| summary.for_comparison(&comparison));
        Some(Self { comparison, summary, ..self.clone() })
    }

    /// Returns how many rows both texts have together, or this one when it is alone.
    pub fn row_count(&self) -> usize {
        let count = match self.arrangement {
            RowArrangement::Beside => self.comparison.row_count(),
            RowArrangement::Joined => self.comparison.joined_row_count(),
            RowArrangement::Alone => self.comparison.text(self.side).line_count(),
        };
        self.shown_place(self.order(), count)
    }

    /// Returns how many rows this text has.
    pub(crate) fn own_row_count(&self) -> usize {
        self.row_count_on(self.side)
    }

    /// Returns the row of this text that shows `line`. All folded lines are in one.
    pub(crate) fn row_of_line(&self, line: LineIndex) -> DisplayRow {
        DisplayRow::new(self.shown_place(ComparisonOrder::Lines(self.side), line.get()))
    }

    /// Returns the line that `row` of this text shows, the first one of folded lines. Rows past the end go on below the last line.
    pub(crate) fn line_of_row(&self, row: DisplayRow) -> LineIndex {
        self.line_on(self.side, row)
    }

    /// Returns the row of the comparison that `line` of this text is in, or `None` past its last line.
    pub fn place_of_line(&self, line: LineIndex) -> Option<usize> {
        (line.get() < self.comparison.text(self.side).line_count()).then(|| self.place_of(self.row_of_line(line)))
    }

    /// Returns the row of the comparison that `row` of this text is in. Rows past the end go on below the last one.
    pub(crate) fn place_of(&self, row: DisplayRow) -> usize {
        self.place_on(self.side, row)
    }

    /// Returns the row of this text that is in the row `place` of the comparison: the one above it where this text has none, or the first one when there is
    /// none above it either.
    pub(crate) fn row_at(&self, place: usize) -> DisplayRow {
        let own_count = self.own_row_count();
        let Some(compared) = self.row(place) else {
            return DisplayRow::new(own_count.saturating_add(place.saturating_sub(self.row_count())));
        };
        self.line_in(compared).map_or_else(|| DisplayRow::new(self.rows_above(place, own_count).saturating_sub(1)), |line| self.row_of_line(line))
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
        let line = self.line_on(side, row);
        let place = match self.arrangement {
            RowArrangement::Beside => self.comparison.row_of(side, line),
            RowArrangement::Joined => self.comparison.joined_row_of(side, line),
            RowArrangement::Alone => return row.get(),
        };
        place.map_or_else(|| self.row_count().saturating_add(row.get().saturating_sub(self.row_count_on(side))), |place| self.shown_place(self.order(), place))
    }

    /// Returns how many rows the text on `side` has.
    fn row_count_on(&self, side: ComparedSide) -> usize {
        self.shown_place(ComparisonOrder::Lines(side), self.comparison.text(side).line_count())
    }

    /// Returns the line that `row` of the text on `side` shows.
    fn line_on(&self, side: ComparedSide, row: DisplayRow) -> LineIndex {
        LineIndex::new(self.place_shown(ComparisonOrder::Lines(side), row.get()))
    }

    /// Returns the order that the rows of the comparison are in.
    const fn order(&self) -> ComparisonOrder {
        match self.arrangement {
            RowArrangement::Beside => ComparisonOrder::Rows,
            RowArrangement::Joined => ComparisonOrder::JoinedRows,
            RowArrangement::Alone => ComparisonOrder::Lines(self.side),
        }
    }

    /// Returns where `place` in `order` is among the places that are left when equal lines are folded.
    fn shown_place(&self, order: ComparisonOrder, place: usize) -> usize {
        self.summary.as_ref().map_or(place, |summary| summary.shown_place(&self.comparison, order, place))
    }

    /// Returns the place in `order` that is number `shown` of those that are left when equal lines are folded.
    fn place_shown(&self, order: ComparisonOrder, shown: usize) -> usize {
        self.summary.as_ref().map_or(shown, |summary| summary.place_shown(&self.comparison, order, shown))
    }

    /// Returns the lines in the row `place`, the first ones of folded lines, or `None` past the last one.
    pub fn row(&self, place: usize) -> Option<ComparedRow> {
        let among_all = self.place_shown(self.order(), place);
        match self.arrangement {
            RowArrangement::Beside => self.comparison.row(among_all),
            RowArrangement::Joined => self.comparison.joined_row(among_all),
            RowArrangement::Alone => {
                let line = LineIndex::new(among_all);
                (among_all < self.comparison.text(self.side).line_count()).then_some(line).map(|line| ComparedRow {
                    left: Some(line),
                    right: Some(line),
                    is_equal: !self.comparison.is_changed(self.side, line),
                })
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
