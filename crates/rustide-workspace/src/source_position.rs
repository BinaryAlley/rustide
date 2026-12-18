//! The [`SourcePosition`] type.

/// A position in a file as tools report it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourcePosition {
    /// The line, counted from 1.
    pub line: u32,
    /// The column, counted from 1 in UTF-16 units, or `None` when only the line is known.
    pub column: Option<u32>,
}
