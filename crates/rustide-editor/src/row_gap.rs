//! The [`RowGap`] type.

use crate::DisplayRow;

/// Room between two rows that holds something that is no text of the document, such as an editor embedded between the lines. Like a hint it is no row: it
/// only moves the rows below it down.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowGap {
    /// The row it stands below.
    pub row: DisplayRow,
    /// How high it is, in heights of a row; at least one.
    pub rows: usize,
}
