//! The [`Movement`] type.

use crate::DisplayRow;

/// Where a caret movement goes (EDITOR-049 to EDITOR-054).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Movement {
    /// One character to the left, or to the end of the line above.
    Left,
    /// One character to the right, or to the start of the line below.
    Right,
    /// To the start of the word to the left.
    WordLeft,
    /// To the start of the word to the right.
    WordRight,
    /// One row up, keeping the column.
    Up,
    /// One row down, keeping the column.
    Down,
    /// Up by a page of the given number of rows.
    PageUp(usize),
    /// Down by a page of the given number of rows.
    PageDown(usize),
    /// To the line's first character that is not white space, or to its start when already there.
    LineStart,
    /// To the end of the line.
    LineEnd,
    /// To a row, keeping the column, as moving to the top or bottom of the view does (EDITOR-054).
    Row(DisplayRow),
    /// To the start of the text.
    DocumentStart,
    /// To the end of the text.
    DocumentEnd,
}
