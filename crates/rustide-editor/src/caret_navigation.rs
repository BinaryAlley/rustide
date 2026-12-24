//! Where caret movements land in a text, and the visual columns that up and down keep.

use rustide_text::{ByteOffset, LineIndex, TextSnapshot};

use crate::{
    caret_steps::{character_length_after, character_length_before, indentation_length, word_deletion_length_after, word_step_after, word_step_before},
    visual_columns::{offset_at_column, text_columns},
    word_lengths::word_lengths_around,
};

/// Returns the offset one character before `offset`, treating a CRLF line break as one character.
pub(crate) fn previous_boundary(snapshot: &TextSnapshot, offset: ByteOffset) -> ByteOffset {
    ByteOffset::new(offset.get().saturating_sub(character_length_before(snapshot.chars_before(offset))))
}

/// Returns the offset one character after `offset`, treating a CRLF line break as one character.
pub(crate) fn next_boundary(snapshot: &TextSnapshot, offset: ByteOffset) -> ByteOffset {
    ByteOffset::new(offset.get().saturating_add(character_length_after(snapshot.chars_after(offset))))
}

/// Returns the start of the word to the right of `offset`: past the rest of the word or punctuation run, then past
/// spaces. At the end of a line it is the start of the next line.
pub(crate) fn word_right(snapshot: &TextSnapshot, offset: ByteOffset) -> ByteOffset {
    ByteOffset::new(offset.get().saturating_add(word_step_after(snapshot.chars_after(offset))))
}

/// Returns where the text ends that Ctrl+Delete deletes from `offset` on: the start of the word to the right, on the next
/// line when `offset` is at the end of its line.
pub(crate) fn word_deletion_end(snapshot: &TextSnapshot, offset: ByteOffset) -> ByteOffset {
    ByteOffset::new(offset.get().saturating_add(word_deletion_length_after(snapshot.chars_after(offset))))
}

/// Returns the start of the word to the left of `offset`: back past spaces, then past the word or punctuation run. At
/// the start of a line it is the end of the line before.
pub(crate) fn word_left(snapshot: &TextSnapshot, offset: ByteOffset) -> ByteOffset {
    ByteOffset::new(offset.get().saturating_sub(word_step_before(snapshot.chars_before(offset))))
}

/// Returns the run of word, punctuation or space characters around `offset` on its line, as double-clicking selects.
pub(crate) fn word_around(snapshot: &TextSnapshot, offset: ByteOffset) -> (ByteOffset, ByteOffset) {
    let (before, after) = word_lengths_around(snapshot.chars_before(offset), snapshot.chars_after(offset));
    (ByteOffset::new(offset.get().saturating_sub(before)), ByteOffset::new(offset.get().saturating_add(after)))
}

/// Returns the first character on `line` that is not a space, or the line's end when it has none.
pub(crate) fn first_non_space(snapshot: &TextSnapshot, line: LineIndex) -> ByteOffset {
    let start = snapshot.line_start(line).unwrap_or_default();
    ByteOffset::new(start.get().saturating_add(snapshot.line_text(line).map_or(0, |text| indentation_length(text.chars()))))
}

/// Returns the visual column of `offset` on its line: characters before it, with tabs reaching the next tab stop.
pub fn visual_column(snapshot: &TextSnapshot, offset: ByteOffset, tab_size: usize) -> usize {
    let line = snapshot.line_of(offset);
    let start = snapshot.line_start(line).unwrap_or_default();
    snapshot.text_in(start..snapshot.floor_to_character(offset).max(start)).map_or(0, |before| text_columns(&before, tab_size))
}

/// Returns the offset on `line` closest to visual column `column`, not past the line's end.
pub fn offset_at_visual_column(snapshot: &TextSnapshot, line: LineIndex, column: usize, tab_size: usize) -> ByteOffset {
    let start = snapshot.line_start(line).unwrap_or_default();
    let Some(text) = snapshot.line_text(line) else { return start };
    ByteOffset::new(start.get().saturating_add(offset_at_column(&text, column, tab_size)))
}

#[cfg(test)]
#[path = "../tests/unit/caret_navigation.rs"]
mod tests;
