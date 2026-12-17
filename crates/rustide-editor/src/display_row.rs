//! The [`DisplayRow`] type.

use std::fmt;

/// A row the editor shows, counted from 0. Rows differ from lines where collapsed regions hide lines.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct DisplayRow(usize);

impl DisplayRow {
    /// Creates the row `rows` rows below the first.
    pub const fn new(rows: usize) -> Self {
        Self(rows)
    }

    /// Returns the number of rows above this one.
    pub const fn get(self) -> usize {
        self.0
    }
}

impl fmt::Display for DisplayRow {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}
