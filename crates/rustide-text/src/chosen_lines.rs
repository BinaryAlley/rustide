//! The [`ChosenLines`] type.

use std::ops::Range;

use crate::{LineIndex, TextComparison, TextDifference};

/// Which lines of a difference are taken over into the other text (COMPARE-080 to COMPARE-083).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub enum ChosenLines {
    /// The whole difference.
    #[default]
    All,
    /// These lines of the right text, with the removed ones that stand beside them.
    Added(Range<LineIndex>),
    /// These lines of the left text, with the added ones that stand beside them.
    Removed(Range<LineIndex>),
}

impl TextComparison {
    /// Returns the part of the difference number `index` that has `lines`: whole rows, so that a line goes together with the one beside it. Where the part has
    /// no lines on a side, both ends are the line before which they would be. Returns `None` when there is no such difference, or when `lines` are none or not
    /// all in it.
    pub fn part_of_difference(&self, index: usize, lines: &ChosenLines) -> Option<TextDifference> {
        let whole = self.difference(index)?;
        let (chosen, on_side) = match lines {
            ChosenLines::All => return Some(whole),
            ChosenLines::Added(chosen) => (chosen, &whole.right_lines),
            ChosenLines::Removed(chosen) => (chosen, &whole.left_lines),
        };
        if chosen.is_empty() || chosen.start < on_side.start || chosen.end > on_side.end {
            return None;
        }
        let first = on_side.start.get();
        let rows = chosen.start.get() - first..chosen.end.get() - first;
        let in_rows = |side: &Range<LineIndex>| {
            let line_at = |row: usize| LineIndex::new((side.start.get() + row).min(side.end.get()));
            line_at(rows.start)..line_at(rows.end)
        };
        Some(TextDifference {
            left_lines: in_rows(&whole.left_lines),
            right_lines: in_rows(&whole.right_lines),
            rows: whole.rows.start + rows.start..whole.rows.start + rows.end,
        })
    }
}

#[cfg(test)]
#[path = "../tests/unit/chosen_lines.rs"]
mod tests;
