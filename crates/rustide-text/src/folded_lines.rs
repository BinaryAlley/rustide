//! The [`FoldedLines`] type.

use crate::LineIndex;

/// Neighboring equal lines of a compared text that the summary shows as one row ([`crate::ComparisonSummary`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FoldedLines {
    /// The first of them, whose row it is.
    pub first: LineIndex,
    /// How many there are.
    pub count: usize,
}
