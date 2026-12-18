//! The [`DocumentEdit`] type.

use std::ops::Range;

use rustide_text::{ByteOffset, LineIndex, TextPosition};

use crate::{SourcePosition, navigation_history::mapped_position};

/// An edit of a document, as places that a tool reported follow it (ERRORLIST-033).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DocumentEdit {
    /// The text that was replaced.
    pub(crate) replaced: Range<TextPosition>,
    /// Where the text that replaced it ends.
    pub(crate) new_end: TextPosition,
}

impl DocumentEdit {
    /// Returns where the code at `position` is after the edit: code behind the edit moves with it, and code that was deleted leaves its place where it was.
    ///
    /// Columns of a tool count UTF-16 units and those of an edit count bytes, which is the same for text in ASCII. For other text, an edit before the place in
    /// its own line moves the column by the bytes instead of the units; the line is always right.
    ///
    /// An edit whose text ends before it starts moves nothing.
    pub(crate) fn map(&self, position: SourcePosition) -> SourcePosition {
        if self.replaced.start > self.replaced.end {
            return position;
        }
        let offset = position.column.map_or(0, from_number);
        let before = TextPosition::new(LineIndex::new(from_number(position.line)), ByteOffset::new(offset));
        let after = mapped_position(before, &self.replaced, self.new_end);
        if after == before {
            return position;
        }
        SourcePosition { line: to_number(after.line.get()), column: position.column.map(|_| to_number(after.offset_in_line.get())) }
    }
}

/// Returns the index, counted from 0, of the line or column with the number `number`, counted from 1.
fn from_number(number: u32) -> usize {
    usize::try_from(number).unwrap_or(usize::MAX).saturating_sub(1)
}

/// Returns the number, counted from 1, of the line or column at `index`, counted from 0.
fn to_number(index: usize) -> u32 {
    u32::try_from(index.saturating_add(1)).unwrap_or(u32::MAX)
}
