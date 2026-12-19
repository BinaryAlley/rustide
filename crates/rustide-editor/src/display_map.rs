//! The [`DisplayMap`] type.

use std::ops::RangeInclusive;

use rustide_text::LineIndex;

use crate::DisplayRow;

/// Which lines the editor shows as which rows, with the lines of collapsed regions hidden. Looking up a row or a line
/// takes time logarithmic in the number of collapsed regions, never proportional to the document.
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
        Self { line_count, hidden: merged, hidden_through, start_rows }
    }

    /// Returns the number of rows shown.
    pub fn row_count(&self) -> usize {
        self.line_count.saturating_sub(self.hidden_through.last().copied().unwrap_or_default()).max(1)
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
