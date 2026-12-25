//! The [`BracketLevel`] type.

use rustide_text::LineIndex;

/// A bracket with a partner and how deep the pair is nested (BRACKET-020).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BracketLevel {
    /// Its line.
    pub line: LineIndex,
    /// Where it is in its line, in bytes.
    pub offset: usize,
    /// How many pairs of `()`, `[]` and `{}` are around it.
    pub level: usize,
}
