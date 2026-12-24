//! The [`SearchableText`] type.

use std::{mem, ops::Range};

use rustide_editor::{DisplayMap, TextMarks};
use rustide_text::{Bias, ByteOffset, EditedText, LineIndex, TextBuffer, TextChange, TextEdit, TextError, TextSnapshot, TextVersion};
use rustide_user_interface::{MarkedText, OutputPlace};
use rustide_workspace::{OUTPUT_TAB_SIZE, OutputSnapshot};

/// The text of an output in the form in which features search and mark it (QUICKFIND-036): the lines of one [`OutputSnapshot`], joined by line breaks, with
/// versions that follow each other also from output to output.
///
/// An output is written in lines and drops the oldest ones, and knows no versions. So this is a second form of its text, which follows the first by edits. They
/// are worked out with [`Self::next`] on a background thread, because an output can have hundreds of megabytes, and taken over with [`Self::take_over`].
#[derive(Debug)]
pub(crate) struct SearchableText {
    /// The text.
    buffer: TextBuffer,
    /// The version that it began with. Those before it were of a text that this one does not come from.
    first_version: TextVersion,
    /// The lines of it.
    lines: OutputSnapshot,
    /// The output that they are from, or `None` before the first one.
    output: Option<&'static str>,
    /// Which lines are shown as which rows, which are the same here.
    rows: DisplayMap,
}

/// What the text becomes.
#[derive(Debug)]
pub(crate) struct NextText {
    /// The text after the edits, or `None` when it stays as it is.
    edited: Option<EditedText>,
    /// Its lines.
    lines: OutputSnapshot,
    /// The output that they are from.
    output: Option<&'static str>,
}

impl SearchableText {
    /// Creates a text without lines whose version is later than `last`, the one of the text before it.
    pub(crate) fn after(last: TextVersion) -> Self {
        let first_version = last.next();
        Self {
            buffer: TextBuffer::from_snapshot(TextSnapshot::new("", first_version)),
            first_version,
            lines: OutputSnapshot::default(),
            output: None,
            rows: DisplayMap::new(1, []),
        }
    }

    /// Returns the version of the text.
    pub(crate) const fn version(&self) -> TextVersion {
        self.buffer.version()
    }

    /// Returns the lines of the text.
    pub(crate) const fn lines(&self) -> &OutputSnapshot {
        &self.lines
    }

    /// Returns the output that the text is from.
    pub(crate) const fn output(&self) -> Option<&'static str> {
        self.output
    }

    /// Returns whether the text has the lines `lines` of `output`.
    pub(crate) fn is_of(&self, output: Option<&'static str>, lines: &OutputSnapshot) -> bool {
        let numbers = |of: &OutputSnapshot| (of.emptied_count(), of.removed_line_count(), of.line_count(), of.byte_count());
        self.output == output && numbers(&self.lines) == numbers(lines)
    }

    /// Returns what works out the text that has the lines `lines` of `output`. Run it on a background thread.
    pub(crate) fn next(&self, output: Option<&'static str>, lines: OutputSnapshot) -> impl FnOnce() -> Result<NextText, TextError> + Send + use<> {
        let (text, before) = (self.buffer.snapshot(), self.lines.clone());
        let is_same_output = self.output == output && before.emptied_count() == lines.emptied_count();
        move || {
            let edits = if is_same_output { edits_between(&text, &before, &lines) } else { None }.unwrap_or_else(|| vec![replacement(&text, &lines)]);
            let edited = if edits.is_empty() { None } else { Some(EditedText::new(&text, &edits)?) };
            Ok(NextText { edited, lines, output })
        }
    }

    /// Makes `next` the text, and returns the lines that it had before, which are to be dropped on a background thread.
    ///
    /// # Errors
    ///
    /// Returns [`TextError::OtherVersion`] when it was worked out for an earlier text.
    pub(crate) fn take_over(&mut self, next: NextText) -> Result<OutputSnapshot, TextError> {
        if let Some(edited) = next.edited {
            self.buffer.put(&edited)?;
        }
        self.rows = DisplayMap::new(self.buffer.snapshot().line_count(), []);
        self.output = next.output;
        Ok(mem::replace(&mut self.lines, next.lines))
    }

    /// Returns where `place` of these lines is in the text.
    pub(crate) fn offset_of(&self, place: OutputPlace) -> ByteOffset {
        let start = self.buffer.snapshot().line_start(LineIndex::new(place.line)).unwrap_or_default();
        ByteOffset::new(start.get().saturating_add(place.offset))
    }

    /// Returns where `offset` of the text is in its lines.
    pub(crate) fn place_of(&self, offset: ByteOffset) -> OutputPlace {
        let snapshot = self.buffer.snapshot();
        let line = snapshot.line_of(offset);
        let start = snapshot.line_start(line).unwrap_or_default();
        OutputPlace { line: line.get(), offset: offset.get().saturating_sub(start.get()) }
    }

    /// Returns which line of the text the line at `index` of `lines` is, the lines of the same output a moment later, or `None` when it is not there yet.
    pub(crate) fn line_of(&self, index: usize, lines: &OutputSnapshot) -> Option<LineIndex> {
        if lines.emptied_count() != self.lines.emptied_count() {
            return None;
        }
        let is_notice = |of: &OutputSnapshot| of.removed_line_count() > 0;
        if index == 0 && is_notice(lines) {
            return is_notice(&self.lines).then(LineIndex::default);
        }
        self.lines.index_of(lines.number_of(index)).map(LineIndex::new)
    }
}

impl MarkedText for SearchableText {
    fn snapshot(&self) -> TextSnapshot {
        self.buffer.snapshot()
    }

    fn change_since(&self, version: TextVersion) -> Option<TextChange> {
        self.buffer.changed_since(version).ok().flatten()
    }

    fn offset_now(&self, offset: ByteOffset, version: TextVersion, bias: Bias) -> Option<ByteOffset> {
        if version < self.first_version { None } else { self.buffer.map_offset(offset, version, bias).ok() }
    }

    fn display_map(&self) -> &DisplayMap {
        &self.rows
    }

    fn tab_size(&self) -> usize {
        OUTPUT_TAB_SIZE
    }

    fn knows(&self, marks: &TextMarks) -> bool {
        (self.first_version..=self.version()).contains(&marks.version())
    }
}

/// Returns the edits that make `text`, the lines `before`, the lines `after` of the same output a moment later: what was removed at the top goes, the last line
/// may go on, and new lines come at the end. It is `None` when no line is left of those before.
fn edits_between(text: &TextSnapshot, before: &OutputSnapshot, after: &OutputSnapshot) -> Option<Vec<TextEdit>> {
    let mut edits = Vec::new();
    if after.removed_line_count() != before.removed_line_count() {
        // Lines are numbered from 0, so the first one that is left has the number of those that are gone.
        let first_kept = before.index_of(after.removed_line_count())?;
        let notice = after.line(0).map_or("", |line| line.text);
        edits.push(TextEdit::new(ByteOffset::default()..text.line_start(LineIndex::new(first_kept))?, format!("{notice}\n")));
    }
    let last = before.line_count().checked_sub(1)?;
    let last_now = after.index_of(before.number_of(last))?;
    // Nothing but the last line changes, and only at its end.
    let mut added = after.line(last_now)?.text.get(before.line(last)?.text.len()..)?.to_owned();
    push_lines(&mut added, after, last_now.saturating_add(1)..after.line_count());
    if !added.is_empty() {
        edits.push(TextEdit::insert(text.length(), added));
    }
    Some(edits)
}

/// Returns the edit that puts `lines` in the place of all of `text`.
fn replacement(text: &TextSnapshot, lines: &OutputSnapshot) -> TextEdit {
    let mut all = lines.line(0).map_or_default(|line| line.text.to_owned());
    push_lines(&mut all, lines, 1..lines.line_count());
    TextEdit::new(ByteOffset::default()..text.length(), all)
}

/// Adds the lines at `indexes` of `lines` to `text`, each behind a line break.
fn push_lines(text: &mut String, lines: &OutputSnapshot, indexes: Range<usize>) {
    for line in indexes.filter_map(|index| lines.line(index)) {
        text.push('\n');
        text.push_str(line.text);
    }
}

#[cfg(test)]
#[path = "../tests/unit/searchable_text.rs"]
mod tests;
