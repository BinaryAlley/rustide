//! Putting lines of one text in the place of lines of another.

use std::{borrow::Cow, ops::Range};

use crate::{ByteOffset, LineEnding, LineIndex, TextEdit, TextSnapshot};

/// Returns the edit that puts `source_lines` of `source` in the place of `lines` of `text`, or before the line at which these start when there are none.
/// Nothing else in `text` changes, except that its last line gets a line break when lines come after it, and loses it when they go.
///
/// A line break stands between two lines, so a text that ends with one has an empty line at its end. The lines that come get the line break of the first line
/// of `text`; without one, that of `source` (COMPARE-086). Lines past the end of a text count as its end.
pub fn edit_with_lines_of(text: &TextSnapshot, lines: Range<LineIndex>, source: &TextSnapshot, source_lines: Range<LineIndex>) -> TextEdit {
    let count = text.line_count();
    let first = lines.start.get().min(count);
    let end = lines.end.get().clamp(first, count);
    let line_break = first_line_break(text).or_else(|| first_line_break(source)).unwrap_or(LineEnding::LineFeed).as_str();
    let last_source = source_lines.end.get().min(source.line_count());
    let taken = (source_lines.start.get()..last_source).filter_map(|line| source.line_text(LineIndex::new(line)));
    let start_of = |line: usize| text.line_start(LineIndex::new(line)).unwrap_or_else(|| text.length());
    if end < count {
        return TextEdit { range: start_of(first)..start_of(end), text: taken.flat_map(|line| [line, Cow::Borrowed(line_break)]).collect() };
    }
    // The last line has no line break of its own: the one before the first replaced line goes with the lines.
    match first.checked_sub(1).and_then(|before| text.line_end(LineIndex::new(before))) {
        Some(start) => TextEdit { range: start..text.length(), text: taken.flat_map(|line| [Cow::Borrowed(line_break), line]).collect() },
        None => TextEdit { range: ByteOffset::default()..text.length(), text: taken.collect::<Vec<_>>().join(line_break) },
    }
}

/// Returns the line break at the end of the first line of `text`, if it has more than one.
fn first_line_break(text: &TextSnapshot) -> Option<LineEnding> {
    let (end, next) = text.line_end(LineIndex::default()).zip(text.line_start(LineIndex::new(1)))?;
    LineEnding::detect(&text.text_in(end..next).ok()?)
}

#[cfg(test)]
#[path = "../tests/unit/lines_of_other_text.rs"]
mod tests;
