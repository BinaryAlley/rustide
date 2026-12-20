//! The [`ComparedRow`] type.

use crate::LineIndex;

/// One row of two texts that are beside each other ([`crate::LineComparison`]). At least one side has a line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ComparedRow {
    /// The line of the left text, or `None` for a gap.
    pub left: Option<LineIndex>,
    /// The line of the right text, or `None` for a gap.
    pub right: Option<LineIndex>,
    /// Whether both sides have a line and the two are equal.
    pub is_equal: bool,
}
