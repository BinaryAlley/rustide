//! Putting lines of one text in the place of lines of another.

use std::ops::Range;

use crate::{ByteOffset, LineEnding, LineIndex, TextEdit, TextSnapshot};

/// The text of an edit while it is put together, in which no two line breaks become one.
struct ComingText {
    /// What is there so far.
    text: String,
    /// Whether a carriage return stands right before what comes next, there or in front of the edit.
    is_after_return: bool,
}

impl ComingText {
    /// Creates the text of an edit that begins at `start` of `text`.
    fn at(text: &TextSnapshot, start: ByteOffset) -> Self {
        Self { text: String::new(), is_after_return: text.character_before(start) == Some('\r') }
    }

    /// Adds `text`, which has no line break.
    fn add_text(&mut self, text: &str) {
        self.text.push_str(text);
        self.is_after_return &= text.is_empty();
    }

    /// Adds `line_break`. A line feed right after a carriage return would end the same line once more, and an empty line would be gone, so both characters
    /// are written there.
    fn add_break(&mut self, line_break: LineEnding) {
        let is_joining = line_break == LineEnding::LineFeed && self.is_after_return;
        let written = if is_joining { LineEnding::CarriageReturnLineFeed } else { line_break };
        self.text.push_str(written.as_str());
        self.is_after_return = written == LineEnding::CarriageReturn;
    }

    /// Returns the edit that puts this in the place of `range` of `text`.
    fn into_edit(mut self, text: &TextSnapshot, range: Range<ByteOffset>) -> TextEdit {
        if self.is_after_return && text.character_after(range.end) == Some('\n') {
            // The line above keeps its end, and the empty one below stays a line.
            self.text.push('\n');
        }
        TextEdit { range, text: self.text }
    }
}

/// Returns the edit that puts `source_lines` of `source` in the place of `lines` of `text`, or before the line at which these start when there are none.
/// Nothing else in `text` changes, except that its last line gets a line break when lines come after it, and loses it when they go.
///
/// A line break stands between two lines, so a text that ends with one has an empty line at its end. The lines that come keep their line breaks (COMPARE-086).
/// Only when each text has a single kind of them, and not the same one, do they get that of `text`, as Git converts whole files. Where a carriage return and a
/// line feed would come together and be one line break, both are written for the first, so that no line is lost. Lines past the end of a text count as its
/// end.
pub fn edit_with_lines_of(text: &TextSnapshot, lines: Range<LineIndex>, source: &TextSnapshot, source_lines: Range<LineIndex>) -> TextEdit {
    let count = text.line_count();
    let first = lines.start.get().min(count);
    let end = lines.end.get().clamp(first, count);
    let converted = converted_break(text, source);
    let any_break = || first_line_break(text).or_else(|| first_line_break(source)).unwrap_or(LineEnding::LineFeed);
    let own_break = |line: usize| converted.or_else(|| line_break_of(source, line));
    let break_above = |line: usize| line.checked_sub(1).and_then(own_break);
    let taken = source_lines.start.get()..source_lines.end.get().min(source.line_count());
    if end < count {
        let range = start_of(text, first)..start_of(text, end);
        let replaced_break = || end.checked_sub(1).filter(|last| *last >= first).and_then(|last| line_break_of(text, last));
        let mut coming = ComingText::at(text, range.start);
        for line in taken {
            coming.add_text(&source.line_text(LineIndex::new(line)).unwrap_or_default());
            // Only the last line of the source has none.
            coming.add_break(own_break(line).or_else(replaced_break).or_else(|| break_above(line)).unwrap_or_else(any_break));
        }
        return coming.into_edit(text, range);
    }
    // The last line has no line break of its own: when nothing comes, the one before the first replaced line goes with the lines.
    let start = match first.checked_sub(1).and_then(|above| text.line_end(LineIndex::new(above))) {
        Some(above) if taken.is_empty() => above,
        _ => start_of(text, first),
    };
    let mut coming = ComingText::at(text, start);
    for line in taken.clone() {
        if line > taken.start || (first == count && first > 0) {
            coming.add_break(break_above(line).or_else(|| own_break(line)).unwrap_or_else(any_break));
        }
        coming.add_text(&source.line_text(LineIndex::new(line)).unwrap_or_default());
    }
    coming.into_edit(text, start..text.length())
}

/// Returns the edits that put `source_lines` of `source` in the place of `lines` of `text`, as [`edit_with_lines_of`] says. When these were the last lines that
/// differ, `text` becomes `source` to the byte: every line break that is another one there changes too, so that taking one difference after the other ends with
/// the same text as taking all of them at once (COMPARE-086).
pub fn edits_with_lines_of(text: &TextSnapshot, lines: Range<LineIndex>, source: &TextSnapshot, source_lines: Range<LineIndex>) -> Vec<TextEdit> {
    edits_with_parts_of(text, source, &[(lines, source_lines)])
}

/// Returns the edits that put the second lines of each of `parts`, which are of `source`, in the place of the first ones, which are of `text`, as
/// [`edits_with_lines_of`] does for one pair. The parts are in the order of the text and do not overlap.
pub fn edits_with_parts_of(text: &TextSnapshot, source: &TextSnapshot, parts: &[(Range<LineIndex>, Range<LineIndex>)]) -> Vec<TextEdit> {
    edits_to_same_text(text, source, parts).unwrap_or_else(|| {
        let edit_of = |(lines, source_lines): &(Range<LineIndex>, Range<LineIndex>)| edit_with_lines_of(text, lines.clone(), source, source_lines.clone());
        parts.iter().map(edit_of).collect()
    })
}

/// Returns the edits that make `text` into `source`, when apart from `parts` both have the same lines.
fn edits_to_same_text(text: &TextSnapshot, source: &TextSnapshot, parts: &[(Range<LineIndex>, Range<LineIndex>)]) -> Option<Vec<TextEdit>> {
    let mut edits = Vec::new();
    let (mut done, mut source_done) = (0_usize, 0_usize);
    for (lines, source_lines) in parts {
        let (first, end) = (lines.start.get(), lines.end.get());
        let (source_first, source_end) = (source_lines.start.get(), source_lines.end.get());
        if end < first || source_end < source_first || first.checked_sub(done)? != source_first.checked_sub(source_done)? {
            return None;
        }
        add_other_breaks(&mut edits, text, done..first, source, source_done)?;
        let coming = source.text_in(start_of(source, source_first)..start_of(source, source_end)).ok()?;
        add_edit(&mut edits, start_of(text, first)..start_of(text, end), &coming);
        (done, source_done) = (end, source_end);
    }
    let (count, source_count) = (text.line_count(), source.line_count());
    if count.checked_sub(done)? != source_count.checked_sub(source_done)? {
        return None;
    }
    add_other_breaks(&mut edits, text, done..count, source, source_done)?;
    Some(edits)
}

/// Adds to `edits` what makes the line breaks of `lines` of `text` into those of as many lines of `source` from `source_first` on. Returns `None` when the
/// lines themselves are not the same.
fn add_other_breaks(edits: &mut Vec<TextEdit>, text: &TextSnapshot, lines: Range<usize>, source: &TextSnapshot, source_first: usize) -> Option<()> {
    let source_range = start_of(source, source_first)..start_of(source, source_first.saturating_add(lines.len()));
    if text.has_same_bytes(start_of(text, lines.start)..start_of(text, lines.end), source, source_range) {
        return Some(());
    }
    let mut start = start_of(text, lines.start).get();
    let both = text.lines_from(LineIndex::new(lines.start)).zip(source.lines_from(LineIndex::new(source_first)));
    for ((line, line_break), (source_line, source_break)) in both.take(lines.len()) {
        if line != source_line {
            return None;
        }
        let end = start.saturating_add(line.len_bytes());
        let written = |ending: Option<LineEnding>| ending.map_or("", LineEnding::as_str);
        start = end.saturating_add(written(line_break).len());
        if line_break != source_break {
            add_edit(edits, ByteOffset::new(end)..ByteOffset::new(start), written(source_break));
        }
    }
    Some(())
}

/// Adds that `text` comes in the place of `range` to `edits`, which all lie before it. Edits that touch stay apart, so that a caret between them, such as one
/// at the start of the first line that differs, keeps its line.
fn add_edit(edits: &mut Vec<TextEdit>, range: Range<ByteOffset>, text: &str) {
    if !range.is_empty() || !text.is_empty() {
        edits.push(TextEdit { range, text: text.to_owned() });
    }
}

/// Returns where the line number `line` of `text` starts, which is the end of the text for one past the last.
fn start_of(text: &TextSnapshot, line: usize) -> ByteOffset {
    text.line_start(LineIndex::new(line)).unwrap_or_else(|| text.length())
}

/// Returns the line break that lines of `source` get in `text`, when both have a single kind and not the same one.
fn converted_break(text: &TextSnapshot, source: &TextSnapshot) -> Option<LineEnding> {
    let (into, from) = first_line_break(text).zip(first_line_break(source))?;
    (into != from && has_only_breaks(text, into) && has_only_breaks(source, from)).then_some(into)
}

/// Returns whether every line break of `text` is `line_break`.
fn has_only_breaks(text: &TextSnapshot, line_break: LineEnding) -> bool {
    let mut bytes = text.chunks().flat_map(str::bytes);
    match line_break {
        LineEnding::LineFeed => bytes.all(|byte| byte != b'\r'),
        LineEnding::CarriageReturn => bytes.all(|byte| byte != b'\n'),
        LineEnding::CarriageReturnLineFeed => {
            let mut is_after_return = false;
            let is_paired = bytes.all(|byte| {
                let is_fitting = is_after_return == (byte == b'\n');
                is_after_return = byte == b'\r';
                is_fitting
            });
            is_paired && !is_after_return
        }
    }
}

/// Returns the line break at the end of the first line of `text`, if it has more than one.
fn first_line_break(text: &TextSnapshot) -> Option<LineEnding> {
    line_break_of(text, 0)
}

/// Returns the line break at the end of the line number `line` of `text`, which the last one does not have.
fn line_break_of(text: &TextSnapshot, line: usize) -> Option<LineEnding> {
    let (end, next) = text.line_end(LineIndex::new(line)).zip(text.line_start(LineIndex::new(line.saturating_add(1))))?;
    LineEnding::detect(&text.text_in(end..next).ok()?)
}

#[cfg(test)]
#[path = "../tests/unit/lines_of_other_text.rs"]
mod tests;
