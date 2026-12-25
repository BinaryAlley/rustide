//! The [`NextStatement`] type.

use std::{
    ffi::OsStr,
    ops::Range,
    path::{Path, PathBuf},
};

use rustide_debug_adapter::CallFrame;
use rustide_text::{ByteOffset, LineIndex, TextSnapshot};
use rustide_workspace::{SourcePosition, in_one_line};
use serde_json::{Map, Value, json};

/// Where the statement is that a paused program runs next, as the debugger told it: lines and columns count from one, columns in UTF-16 code units
/// (DEBUGRUN-044).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct NextStatement {
    /// The file of the statement, by the path that the debugger told.
    path: PathBuf,
    /// Where the statement begins; without a column when the debugger told none.
    start: SourcePosition,
    /// The place behind the end of the statement; `None` when the debugger did not tell it.
    end: Option<SourcePosition>,
}

impl NextStatement {
    /// Returns the next statement of a paused thread whose newest frame is `frame`.
    ///
    /// # Errors
    ///
    /// Returns why there is no statement to show, as a sentence for the user: the debugger knows no source file of the frame, or no line in it, or its path is
    /// none that a file can have (DEBUGRUN-110).
    pub(crate) fn of_frame(frame: &CallFrame) -> Result<Self, String> {
        let Some(source) = &frame.source else {
            return Err(format!("The next statement is in {}, for which the debugger knows no source file.", in_one_line(&frame.name)));
        };
        if source.path.is_empty() {
            return Err("The debugger did not tell a path that a file can have, so it is not known where the next statement is.".to_owned());
        }
        if frame.line == 0 {
            return Err(format!("The debugger did not tell the line of the next statement in {}.", in_one_line(&source.name)));
        }
        let is_end_told = frame.end_line > 0 && frame.end_column > 0;
        Ok(Self {
            path: PathBuf::from(&source.path),
            start: SourcePosition { line: frame.line, column: (frame.column > 0).then_some(frame.column) },
            end: is_end_told.then_some(SourcePosition { line: frame.end_line, column: Some(frame.end_column) }),
        })
    }

    /// Returns the path of the statement's file.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Returns the place at which the statement begins, for going there.
    pub(crate) const fn start(&self) -> SourcePosition {
        self.start
    }

    /// Returns the name of the statement's file without its folder, for sentences about it, which are one line (DEBUGRUN-083).
    pub(crate) fn file_name(&self) -> String {
        in_one_line(&self.path.file_name().map_or_else(|| self.path.to_string_lossy(), OsStr::to_string_lossy))
    }

    /// Returns where the statement is in `text`: from the first character of its line that is not white space when the debugger told no column to begin
    /// at, and up to the end of that line when it told no end, or one that is not behind the beginning. A column behind the end of its line is the end of
    /// that line. It is `None` when the text has no such line (DEBUGRUN-044).
    ///
    /// The range never ends before it begins. This reads the indentation of one line at most, however long the text and the line are.
    pub(crate) fn range_in(&self, text: &TextSnapshot) -> Option<Range<ByteOffset>> {
        let line = line_index(self.start.line);
        let (line_start, line_end) = (text.line_start(line)?, text.line_end(line)?);
        let start = match self.start.column {
            Some(column) => offset_in_line(text, line_start..line_end, column),
            None => first_text_in(text, line_start..line_end),
        };
        let told_end = self.end.and_then(|end| {
            let end_line = line_index(end.line);
            Some(offset_in_line(text, text.line_start(end_line)?..text.line_end(end_line)?, end.column?))
        });
        Some(start..told_end.filter(|end| *end > start).unwrap_or(line_end))
    }

    /// Returns the fields of the state `debug.next-statement` that tell the place (DEBUGRUN-045).
    pub(crate) fn to_json(&self) -> Map<String, Value> {
        let mut fields = Map::new();
        fields.insert("path".to_owned(), json!(self.path.to_string_lossy()));
        fields.insert("line".to_owned(), json!(self.start.line));
        fields.extend(self.start.column.map(|column| ("column".to_owned(), json!(column))));
        if let Some(end) = self.end {
            fields.insert("endLine".to_owned(), json!(end.line));
            fields.extend(end.column.map(|column| ("endColumn".to_owned(), json!(column))));
        }
        fields
    }
}

/// Returns the path of the source of `frame`, as the debugger told it; `None` for external code. What is told of the frame is about this file (DEBUGRUN-117).
pub(crate) fn frame_file(frame: &CallFrame) -> Option<PathBuf> {
    frame.source.as_ref().map(|source| PathBuf::from(&source.path))
}

/// Returns the index of the line that the debugger counts as `number`.
fn line_index(number: u32) -> LineIndex {
    LineIndex::new(usize::try_from(number).unwrap_or(usize::MAX).saturating_sub(1))
}

/// Returns where the column that the debugger counts as `column` is in the line of `text` that is at `line`, which is the end of the line when the line is
/// shorter.
fn offset_in_line(text: &TextSnapshot, line: Range<ByteOffset>, column: u32) -> ByteOffset {
    let units_before = usize::try_from(column).unwrap_or(usize::MAX).saturating_sub(1);
    // Both are looked up in the index of the text, which does not read the line.
    text.offset_of_utf16(text.utf16_of(line.start).saturating_add(units_before)).min(line.end)
}

/// Returns where the first character that is not white space is in the line of `text` that is at `line`, which is the end of a line without one.
fn first_text_in(text: &TextSnapshot, line: Range<ByteOffset>) -> ByteOffset {
    let mut offset = line.start;
    for character in text.chars_after(line.start) {
        if offset >= line.end || !character.is_whitespace() {
            break;
        }
        offset = ByteOffset::new(offset.get().saturating_add(character.len_utf8()));
    }
    offset.min(line.end)
}

#[cfg(test)]
#[path = "../tests/unit/next_statement.rs"]
mod tests;
