//! The [`DisplayMap`] type.

use std::ops::{Range, RangeInclusive};

use rustide_text::LineIndex;

use crate::{DisplayRow, RowGap, RowPlace, to_count, to_float};

/// Which lines the editor shows as which rows, with the lines of collapsed regions hidden, above which rows a hint stands, and below which row there is a
/// gap. Looking up a row or a line takes time logarithmic in the number of collapsed regions, never proportional to the document.
///
/// Rows are rows of text, all of the same height. A hint is no row: it only moves the rows below it down. How far down something is, is its offset, in
/// heights of a row. The height of a hint in this unit depends on how the text is drawn, so whoever draws it passes it along. Between offsets and rows it
/// takes time logarithmic in the number of hints.
///
/// A gap ([`RowGap`]) is no row either: it is room below a row, some whole rows high, for something that is no text. The hint of the row below it stands
/// between the gap and that row.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DisplayMap {
    /// The number of lines in the text.
    line_count: usize,
    /// The hidden line ranges, in order, not overlapping.
    hidden: Vec<RangeInclusive<usize>>,
    /// For each hidden range, how many lines are hidden up to and including it.
    hidden_through: Vec<usize>,
    /// For each hidden range, the first row after it: rows from here on show lines below it.
    start_rows: Vec<usize>,
    /// The rows that have a hint above them, in order.
    hint_rows: Vec<DisplayRow>,
    /// The gap between two rows, if there is one.
    gap: Option<RowGap>,
}

impl DisplayMap {
    /// Creates the map of a text of `line_count` lines with the lines in `hidden` hidden. The ranges may overlap and
    /// come in any order.
    pub fn new(line_count: usize, hidden: impl IntoIterator<Item = RangeInclusive<LineIndex>>) -> Self {
        let mut ranges: Vec<RangeInclusive<usize>> = hidden
            .into_iter()
            .map(|range| range.start().get()..=range.end().get().min(line_count.saturating_sub(1)))
            .filter(|range| !range.is_empty())
            .collect();
        ranges.sort_unstable_by_key(|range| *range.start());
        let mut merged: Vec<RangeInclusive<usize>> = Vec::with_capacity(ranges.len());
        for range in ranges {
            match merged.last_mut() {
                Some(last) if *range.start() <= last.end().saturating_add(1) => *last = *last.start()..=(*last.end()).max(*range.end()),
                _ => merged.push(range),
            }
        }
        let mut hidden_through = Vec::with_capacity(merged.len());
        let mut start_rows = Vec::with_capacity(merged.len());
        let mut total = 0_usize;
        for range in &merged {
            start_rows.push(range.start().saturating_sub(total));
            total = total.saturating_add(range.end().saturating_sub(*range.start()).saturating_add(1));
            hidden_through.push(total);
        }
        Self { line_count, hidden: merged, hidden_through, start_rows, hint_rows: Vec::new(), gap: None }
    }

    /// Returns the map with a gap of `rows` heights of a row below the row that shows `line`, in place of the one it had. Without rows there is no gap.
    #[must_use]
    pub fn with_gap(mut self, line: LineIndex, rows: usize) -> Self {
        self.gap = (rows > 0).then(|| RowGap { row: self.row_of_line(line), rows });
        self
    }

    /// Returns the gap between two rows, if there is one.
    pub const fn gap(&self) -> Option<RowGap> {
        self.gap
    }

    /// Returns how many heights of a row the gap above the text of `row` takes: nothing when there is none, or it stands below that row or further down.
    pub fn gap_rows_above(&self, row: DisplayRow) -> usize {
        self.gap.filter(|gap| gap.row < row).map_or(0, |gap| gap.rows)
    }

    /// Returns the map with a hint above each of `lines` that is not hidden. They come in order; a line that comes twice has one hint.
    #[must_use]
    pub fn with_hints(mut self, lines: impl IntoIterator<Item = LineIndex>) -> Self {
        self.hint_rows = lines.into_iter().filter(|line| !self.is_hidden(*line)).map(|line| self.row_of_line(line)).collect();
        self.hint_rows.dedup();
        self
    }

    /// Returns the number of rows shown.
    pub fn row_count(&self) -> usize {
        self.line_count.saturating_sub(self.hidden_through.last().copied().unwrap_or_default()).max(1)
    }

    /// Returns those of `rows` that have a hint above them, in order.
    pub fn hint_rows(&self, rows: Range<DisplayRow>) -> &[DisplayRow] {
        let first = self.hint_rows.partition_point(|row| *row < rows.start);
        let end = self.hint_rows.partition_point(|row| *row < rows.end);
        self.hint_rows.get(first..end).unwrap_or_default()
    }

    /// Returns whether `row` has a hint above it.
    pub fn has_hint(&self, row: DisplayRow) -> bool {
        self.hint_rows.binary_search(&row).is_ok()
    }

    /// Returns how many hints stand above the text of `row`, its own one included.
    pub fn hints_above(&self, row: DisplayRow) -> usize {
        self.hint_rows.partition_point(|hinted| *hinted <= row)
    }

    /// Returns how far down the text of `row` begins, in heights of a row, with hints that are `hint_height` high and the gap. Without hints and a gap,
    /// that is the number of the row. Rows past the end go on below the last one.
    pub fn offset_of_row(&self, row: DisplayRow, hint_height: f32) -> f32 {
        to_float(row.get()) + to_float(self.hints_above(row)) * hint_height + to_float(self.gap_rows_above(row))
    }

    /// Returns what is `offset` heights of a row down, with hints that are `hint_height` high: the inverse of [`Self::offset_of_row`]. Above the text is the
    /// first row or its hint, and rows past the end go on below the last one. In the gap is the row that it stands below.
    pub fn place_at(&self, offset: f32, hint_height: f32) -> RowPlace {
        let offset = offset.max(0.0);
        let gap_end = self.gap.map(|gap| (gap, self.gap_end(gap, hint_height)));
        if let Some((gap, _)) = gap_end.filter(|(gap, end)| offset >= self.offset_of_row(gap.row, hint_height) + 1.0 && offset < *end) {
            return RowPlace { row: gap.row, is_in_hint: false };
        }
        let hints = self.hints_begun_at(offset, hint_height);
        let last_hinted = hints.checked_sub(1).and_then(|last| self.hint_rows.get(last)).copied();
        if let Some(row) = last_hinted.filter(|row| offset < self.offset_of_row(*row, hint_height)) {
            return RowPlace { row, is_in_hint: true };
        }
        let gap_rows = gap_end.filter(|(_, end)| offset >= *end).map_or(0, |(gap, _)| gap.rows);
        let row = DisplayRow::new(to_count(offset - to_float(hints) * hint_height - to_float(gap_rows))).max(last_hinted.unwrap_or_default());
        // A float that is rounded down must not lead to the row above.
        let next = DisplayRow::new(row.get().saturating_add(1));
        RowPlace { row: if offset < self.offset_of_row(next, hint_height) { row } else { next }, is_in_hint: false }
    }

    /// Returns the offset at which `gap` ends, with hints that are `hint_height` high: where the row below it begins, or the hint of that row.
    fn gap_end(&self, gap: RowGap, hint_height: f32) -> f32 {
        let next = DisplayRow::new(gap.row.get().saturating_add(1));
        self.offset_of_row(next, hint_height) - if self.has_hint(next) { hint_height } else { 0.0 }
    }

    /// Returns how many hints that are `hint_height` high begin at `offset` or above it.
    fn hints_begun_at(&self, offset: f32, hint_height: f32) -> usize {
        let (mut first, mut end) = (0, self.hint_rows.len());
        while first < end {
            let middle = usize::midpoint(first, end);
            let top_of = |row: &DisplayRow| to_float(row.get()) + to_float(middle) * hint_height + to_float(self.gap_rows_above(*row));
            let top = self.hint_rows.get(middle).map_or(f32::INFINITY, top_of);
            if top <= offset { first = middle.saturating_add(1) } else { end = middle }
        }
        first
    }

    /// Returns the hidden lines, in ranges that are in order and do not overlap.
    pub(crate) fn hidden_lines(&self) -> &[RangeInclusive<usize>] {
        &self.hidden
    }

    /// Returns whether `line` is hidden inside a collapsed region.
    pub fn is_hidden(&self, line: LineIndex) -> bool {
        let index = self.hidden.partition_point(|range| *range.end() < line.get());
        self.hidden.get(index).is_some_and(|range| range.contains(&line.get()))
    }

    /// Returns the row showing `line`; a hidden line shows as the row of the visible line above it.
    pub fn row_of_line(&self, line: LineIndex) -> DisplayRow {
        let line = line.get().min(self.line_count.saturating_sub(1));
        let index = self.hidden.partition_point(|range| *range.end() < line);
        let hidden_before = index.checked_sub(1).and_then(|before| self.hidden_through.get(before)).copied().unwrap_or_default();
        match self.hidden.get(index) {
            Some(range) if range.contains(&line) => DisplayRow::new(range.start().saturating_sub(1).saturating_sub(hidden_before)),
            _ => DisplayRow::new(line.saturating_sub(hidden_before)),
        }
    }

    /// Returns the line shown in `row`; rows past the end show the last visible line.
    pub fn line_of_row(&self, row: DisplayRow) -> LineIndex {
        let row = row.get().min(self.row_count().saturating_sub(1));
        let index = self.start_rows.partition_point(|start_row| *start_row <= row);
        let hidden_before = index.checked_sub(1).and_then(|before| self.hidden_through.get(before)).copied().unwrap_or_default();
        LineIndex::new(row.saturating_add(hidden_before).min(self.line_count.saturating_sub(1)))
    }
}

#[cfg(test)]
#[path = "../tests/unit/display_map.rs"]
mod tests;
