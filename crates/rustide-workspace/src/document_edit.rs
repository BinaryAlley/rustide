//! The [`DocumentEdit`] type.

use std::ops::Range;

use rustide_text::{TextChange, TextSnapshot};

use crate::SourcePosition;

/// An edit of a document, as places that were reported or found before it follow it (ERRORLIST-033, FINDFILES-039).
///
/// It holds what is needed to move the places, so that moving them reads no text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DocumentEdit {
    /// The text that was replaced. A position without a column is the start of its line.
    pub replaced: Range<SourcePosition>,
    /// Where the text that replaced it ends.
    pub new_end: SourcePosition,
}

impl DocumentEdit {
    /// Creates the edit that made `after` out of `before` by `change`. However long the text and its lines are, this takes no longer.
    pub fn new(before: &TextSnapshot, after: &TextSnapshot, change: TextChange) -> Self {
        Self {
            replaced: SourcePosition::of(change.start, before)..SourcePosition::of(change.old_end, before),
            new_end: SourcePosition::of(change.new_end, after),
        }
    }

    /// Returns the edit that takes this one back.
    #[must_use]
    pub const fn opposite(&self) -> Self {
        Self { replaced: self.replaced.start..self.new_end, new_end: self.replaced.end }
    }

    /// Returns whether the code at `position` is in the text that the edit replaces, so that it is gone afterwards.
    pub fn deletes(&self, position: SourcePosition) -> bool {
        let place = (position.line, column_of(position));
        let Range { start, end } = self.replaced;
        place >= (start.line, column_of(start)) && place < (end.line, column_of(end))
    }

    /// Returns where the code at `position` is after the edit: code behind the edit moves with it, and code that was deleted leaves its place where it was.
    ///
    /// An edit whose text ends before it starts moves nothing.
    pub fn map(&self, position: SourcePosition) -> SourcePosition {
        let Range { start, end } = self.replaced;
        let column = column_of(position);
        let place = (position.line, column);
        if (start.line, column_of(start)) > (end.line, column_of(end)) || place < (start.line, column_of(start)) {
            return position;
        }
        let (line, new_column) = if place < (end.line, column_of(end)) {
            (start.line, column_of(start))
        } else if position.line == end.line {
            (self.new_end.line, column_of(self.new_end).saturating_add(column.saturating_sub(column_of(end))))
        } else {
            (position.line.saturating_sub(end.line).saturating_add(self.new_end.line), column)
        };
        SourcePosition { line, column: position.column.map(|_| new_column) }
    }
}

/// Returns the column of `position`, which is the first one when only its line is known.
fn column_of(position: SourcePosition) -> u32 {
    position.column.unwrap_or(1).max(1)
}
