//! The [`LineIndex`] type.

use std::fmt;

/// A line of a text, counted from 0. Editors show it as the line number one higher.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct LineIndex(usize);

impl LineIndex {
    /// Creates the index of the line `lines` lines after the first.
    pub const fn new(lines: usize) -> Self {
        Self(lines)
    }

    /// Returns the number of lines before this one.
    pub const fn get(self) -> usize {
        self.0
    }
}

impl fmt::Display for LineIndex {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}
