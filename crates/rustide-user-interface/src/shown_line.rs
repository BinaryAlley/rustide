//! The [`ShownLine`] type.

use std::ops::Range;

use rustide_editor::{ShownCharacter, shown_characters};
use rustide_text::{ByteOffset, LineIndex};

use crate::MarkedText;

/// The part of a line that is in view.
#[derive(Debug)]
pub struct ShownLine {
    /// Where the line starts.
    line_start: usize,
    /// Where the line ends, without its line break.
    line_end: usize,
    /// The characters in view.
    characters: Vec<ShownCharacter>,
    /// Where they are in the text.
    range: Range<ByteOffset>,
    /// The column behind the last of them.
    end_column: usize,
}

impl ShownLine {
    /// Returns what is shown of `line` of `text` in `columns`, or `None` when the line ends before them. What follows them is not looked at.
    pub fn new(text: &impl MarkedText, line: LineIndex, columns: Range<usize>) -> Option<Self> {
        let snapshot = text.snapshot();
        let line_text = snapshot.line_text(line)?;
        let line_start = snapshot.line_start(line)?.get();
        let layout = text.line_layout(line);
        let characters: Vec<ShownCharacter> = shown_characters(&line_text, columns, layout).collect();
        let (start, end, end_column) = match (characters.first(), characters.last()) {
            (Some(first), Some(last)) => {
                let length_of_last = || line_text.get(last.offset..).and_then(|rest| rest.chars().next()).map_or(0, char::len_utf8);
                let end = layout.name_at(last.offset).map_or_else(|| last.offset.saturating_add(length_of_last()), |name| name.end);
                (first.offset, end, last.column.saturating_add(last.count))
            }
            _ if line_text.is_empty() => (0, 0, 0),
            _ => return None,
        };
        let at = |offset: usize| ByteOffset::new(line_start.saturating_add(offset));
        Some(Self { line_start, line_end: line_start.saturating_add(line_text.len()), range: at(start)..at(end), characters, end_column })
    }

    /// Returns where what is shown is in the text.
    pub(crate) const fn range(&self) -> &Range<ByteOffset> {
        &self.range
    }

    /// Returns whether `mark` has a part of the line that is further left than what is shown.
    pub(crate) fn is_cut_at_left(&self, mark: &Range<ByteOffset>) -> bool {
        self.range.start.get() > self.line_start && mark.start < self.range.start
    }

    /// Returns the columns in view that `mark` covers, none for an empty one, or `None` when it covers nothing here. One that goes on in the next line covers a
    /// column behind the text, as a selection does.
    pub(crate) fn columns_of(&self, mark: &Range<ByteOffset>) -> Option<Range<usize>> {
        let start = self.column_of(mark.start);
        if mark.is_empty() {
            return Some(start..start);
        }
        let goes_on = mark.end.get() > self.line_end && self.range.end.get() == self.line_end;
        let end = self.column_of(mark.end).saturating_add(usize::from(goes_on));
        (end > start).then_some(start..end)
    }

    /// Returns the column of `offset`, kept in view.
    fn column_of(&self, offset: ByteOffset) -> usize {
        let in_line = offset.get().saturating_sub(self.line_start);
        let index = self.characters.partition_point(|character| character.offset < in_line);
        self.characters.get(index).map_or(self.end_column, |character| character.column)
    }
}
