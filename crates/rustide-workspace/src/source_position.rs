//! The [`SourcePosition`] type.

use rustide_text::{ByteOffset, LineIndex, TextSnapshot};

/// A position in a file as tools report it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct SourcePosition {
    /// The line, counted from 1.
    pub line: u32,
    /// The column, counted from 1 in UTF-16 units, or `None` when only the line is known.
    pub column: Option<u32>,
}

impl SourcePosition {
    /// Returns the position of `offset` in `text`. However long the text and its lines are, this takes no longer.
    pub fn of(offset: ByteOffset, text: &TextSnapshot) -> Self {
        let line = text.line_of(offset);
        let start = text.line_start(line).unwrap_or_default();
        // Both are looked up in the index of the text, which does not read the line.
        let column = text.utf16_of(offset).saturating_sub(text.utf16_of(start));
        Self { line: to_number(line.get()), column: Some(to_number(column)) }
    }

    /// Returns where the position is in `text`: the end of the line when the line is shorter, and the start of the line without a column. It is `None` when the
    /// text has no such line.
    pub fn offset_in(self, text: &TextSnapshot) -> Option<ByteOffset> {
        let index_of = |number: u32| usize::try_from(number).unwrap_or(usize::MAX).saturating_sub(1);
        let line = LineIndex::new(index_of(self.line));
        let (start, end) = (text.line_start(line)?, text.line_end(line)?);
        Some(text.offset_of_utf16(text.utf16_of(start).saturating_add(index_of(self.column.unwrap_or(1)))).min(end))
    }
}

/// Returns the number, counted from 1, of the line or column at `index`, counted from 0.
fn to_number(index: usize) -> u32 {
    u32::try_from(index.saturating_add(1)).unwrap_or(u32::MAX)
}

#[cfg(test)]
#[path = "../tests/unit/source_position.rs"]
mod tests;
