//! The [`RowPlace`] type.

use crate::DisplayRow;

/// What is at a height of the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RowPlace {
    /// The row there, or the one right below the hint there.
    pub row: DisplayRow,
    /// Whether the hint above the row is there and not the row itself.
    pub is_in_hint: bool,
}
