//! Where caret movements land in a text, and the visual columns that up and down keep.

use rustide_text::{ByteOffset, LineIndex, TextSnapshot};

use crate::{
    visual_columns::{offset_at_column, text_columns},
    word_lengths::{CharacterClass, class_of, word_length_after, word_length_before, word_lengths_around},
};

/// Returns the offset one character before `offset`, treating a CRLF line break as one character.
pub(crate) fn previous_boundary(snapshot: &TextSnapshot, offset: ByteOffset) -> ByteOffset {
    let mut before = snapshot.chars_before(offset);
    match (before.next(), before.next()) {
        (Some('\n'), Some('\r')) => ByteOffset::new(offset.get().saturating_sub(2)),
        (Some(character), _) => ByteOffset::new(offset.get().saturating_sub(character.len_utf8())),
        (None, _) => offset,
    }
}

/// Returns the offset one character after `offset`, treating a CRLF line break as one character.
pub(crate) fn next_boundary(snapshot: &TextSnapshot, offset: ByteOffset) -> ByteOffset {
    let mut after = snapshot.chars_after(offset);
    match (after.next(), after.next()) {
        (Some('\r'), Some('\n')) => ByteOffset::new(offset.get().saturating_add(2)),
        (Some(character), _) => ByteOffset::new(offset.get().saturating_add(character.len_utf8())),
        (None, _) => offset,
    }
}

/// Returns the start of the word to the right of `offset`: past the rest of the word or punctuation run, then past
/// spaces. At the end of a line it is the start of the next line.
pub(crate) fn word_right(snapshot: &TextSnapshot, offset: ByteOffset) -> ByteOffset {
    let Some(first) = snapshot.character_after(offset) else { return offset };
    if class_of(first) == CharacterClass::LineBreak {
        return next_boundary(snapshot, offset);
    }
    ByteOffset::new(offset.get().saturating_add(word_length_after(snapshot.chars_after(offset))))
}

/// Returns the start of the word to the left of `offset`: back past spaces, then past the word or punctuation run. At
/// the start of a line it is the end of the line before.
pub(crate) fn word_left(snapshot: &TextSnapshot, offset: ByteOffset) -> ByteOffset {
    let Some(first) = snapshot.character_before(offset) else { return offset };
    if class_of(first) == CharacterClass::LineBreak {
        return previous_boundary(snapshot, offset);
    }
    ByteOffset::new(offset.get().saturating_sub(word_length_before(snapshot.chars_before(offset))))
}

/// Returns the run of word, punctuation or space characters around `offset` on its line, as double-clicking selects.
pub(crate) fn word_around(snapshot: &TextSnapshot, offset: ByteOffset) -> (ByteOffset, ByteOffset) {
    let (before, after) = word_lengths_around(snapshot.chars_before(offset), snapshot.chars_after(offset));
    (ByteOffset::new(offset.get().saturating_sub(before)), ByteOffset::new(offset.get().saturating_add(after)))
}

/// Returns the first character on `line` that is not a space, or the line's end when it has none.
pub(crate) fn first_non_space(snapshot: &TextSnapshot, line: LineIndex) -> ByteOffset {
    let start = snapshot.line_start(line).unwrap_or_default();
    let indentation: usize =
        snapshot.line_text(line).map_or(0, |text| text.chars().take_while(|character| *character == ' ' || *character == '\t').map(char::len_utf8).sum());
    ByteOffset::new(start.get().saturating_add(indentation))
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
