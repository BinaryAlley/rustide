//! The [`LineCursor`] type.

use rustide_workspace::SourcePosition;

/// Goes through the lines of a text from the first on, to tell in which line an offset lies. Lines end as in the editor: with LF, CRLF or CR.
///
/// Offsets have to be asked for in ascending order, so that going through all matches of a text reads it once.
#[derive(Debug, Clone, Copy)]
pub(crate) struct LineCursor<'text> {
    /// The text.
    text: &'text str,
    /// The number of the line, counted from 1.
    number: u32,
    /// The offset at which the line begins.
    start: usize,
    /// The offset at which its line break begins, or the text ends.
    end: usize,
    /// The offset at which the next line begins; `None` in the last one.
    next_start: Option<usize>,
}

impl<'text> LineCursor<'text> {
    /// Creates a cursor at the first line of `text`.
    pub(crate) fn new(text: &'text str) -> Self {
        let mut cursor = Self { text, number: 1, start: 0, end: 0, next_start: None };
        cursor.find_end();
        cursor
    }

    /// Goes on to the line that holds `offset`. One inside a line break belongs to the line that it ends.
    pub(crate) fn advance_to(&mut self, offset: usize) {
        while let Some(next_start) = self.next_start.filter(|next_start| *next_start <= offset) {
            self.number = self.number.saturating_add(1);
            self.start = next_start;
            self.find_end();
        }
    }

    /// Returns the number of the line, counted from 1.
    pub(crate) const fn number(&self) -> u32 {
        self.number
    }

    /// Returns the offset at which the line begins.
    pub(crate) const fn start(&self) -> usize {
        self.start
    }

    /// Returns the line without its line break.
    pub(crate) fn line(&self) -> &'text str {
        self.text.get(self.start..self.end).unwrap_or_default()
    }

    /// Returns the place of `offset`, which is in the line, as tools report it: the column counts UTF-16 units.
    pub(crate) fn position_of(&self, offset: usize) -> SourcePosition {
        let before = self.text.get(self.start..offset.min(self.end)).unwrap_or_default();
        let units = if before.is_ascii() { before.len() } else { before.encode_utf16().count() };
        SourcePosition { line: self.number, column: Some(u32::try_from(units.saturating_add(1)).unwrap_or(u32::MAX)) }
    }

    /// Finds where the line that begins at `start` ends.
    fn find_end(&mut self) {
        let rest = self.text.as_bytes().get(self.start..).unwrap_or_default();
        let Some(length) = rest.iter().position(|byte| matches!(byte, b'\n' | b'\r')) else {
            self.end = self.text.len();
            self.next_start = None;
            return;
        };
        self.end = self.start.saturating_add(length);
        let break_length = if rest.get(length..).is_some_and(|line_break| line_break.starts_with(b"\r\n")) { 2 } else { 1 };
        self.next_start = Some(self.end.saturating_add(break_length));
    }
}

#[cfg(test)]
#[path = "../tests/unit/line_cursor.rs"]
mod tests;
