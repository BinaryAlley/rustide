//! The [`ComparisonSelection`] type: the text that is marked on one side of a comparison.

use std::ops::Range;

use rustide_text::{ComparedRow, TextSnapshot};

use crate::open_comparison::ComparisonSide;

/// A place in a version: the row of the comparison, and the byte in its line.
pub(crate) type ComparisonPlace = (usize, usize);

/// The text that is marked on one side, from where the mouse was pressed to where it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ComparisonSelection {
    /// The side.
    pub(crate) side: ComparisonSide,
    /// Where the mouse was pressed.
    pub(crate) anchor: ComparisonPlace,
    /// Where it is, or was released.
    pub(crate) head: ComparisonPlace,
}

impl ComparisonSelection {
    /// Returns which bytes of `row` are marked, whose line is `length` bytes long, and whether its line break is marked too, or `None` when nothing of it is.
    pub(crate) fn range_in(&self, row: usize, length: usize) -> Option<(Range<usize>, bool)> {
        let (start, end) = (self.anchor.min(self.head), self.anchor.max(self.head));
        if start == end || row < start.0 || row > end.0 {
            return None;
        }
        let from = if row == start.0 { start.1.min(length) } else { 0 };
        let to = if row == end.0 { end.1.min(length) } else { length };
        Some((from..to, row < end.0))
    }

    /// Returns the marked text of `text`, whose lines are in `rows`, or `None` when nothing is marked. A gap is no line, so it leaves none behind.
    pub(crate) fn text(&self, rows: &[ComparedRow], text: &TextSnapshot) -> Option<String> {
        let (start, end) = (self.anchor.min(self.head), self.anchor.max(self.head));
        let marked = rows.iter().enumerate().skip(start.0).take(end.0.saturating_sub(start.0).saturating_add(1));
        let lines = marked.filter_map(|(index, row)| {
            let line = text.line_text(self.side.line_in(row)?)?;
            let (range, _) = self.range_in(index, line.len())?;
            line.get(range).map(str::to_owned)
        });
        let copied = lines.collect::<Vec<_>>().join("\n");
        (!copied.is_empty()).then_some(copied)
    }
}

#[cfg(test)]
#[path = "../tests/unit/comparison_selection.rs"]
mod tests;
