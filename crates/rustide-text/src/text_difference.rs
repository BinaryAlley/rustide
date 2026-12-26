//! The [`TextDifference`] type.

use std::ops::Range;

use crate::LineIndex;

/// Neighboring lines that differ between the two texts of a [`crate::TextComparison`], with an equal line or an end of the texts on both sides of them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextDifference {
    /// The rows it has, as many as the side with more lines.
    pub rows: Range<usize>,
    /// The removed lines of the left text. When there are none, both ends are the line before which the added ones would be.
    pub left_lines: Range<LineIndex>,
    /// The added lines of the right text. When there are none, both ends are the line before which the removed ones were.
    pub right_lines: Range<LineIndex>,
}
