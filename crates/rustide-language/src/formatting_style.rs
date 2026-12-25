//! The [`FormattingStyle`] type.

use rustide_text::LineEnding;

/// How the editor writes the white space of a document, which its formatting follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FormattingStyle {
    /// The columns of one level of indentation.
    pub indent_size: usize,
    /// The columns from one tab stop to the next.
    pub tab_size: usize,
    /// Whether indentation is written with tabs as far as possible.
    pub uses_tabs: bool,
    /// How new lines end.
    pub line_ending: LineEnding,
}
