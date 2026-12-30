//! How far the keys that move the caret along a line go, worked out from the characters around it, so that every text does the same however it is stored.

use crate::word_lengths::{CharacterClass, class_of, word_length_after, word_length_before};

/// Returns the bytes of the first of `after`, the characters after a place. A CRLF line break counts as one character.
pub fn character_length_after(mut after: impl Iterator<Item = char>) -> usize {
    match (after.next(), after.next()) {
        (Some('\r'), Some('\n')) => 2,
        (first, _) => first.map_or(0, char::len_utf8),
    }
}

/// Returns the bytes of the first of `before`, the characters before a place from the nearest one on. A CRLF line break counts as one character.
pub fn character_length_before(mut before: impl Iterator<Item = char>) -> usize {
    match (before.next(), before.next()) {
        (Some('\n'), Some('\r')) => 2,
        (first, _) => first.map_or(0, char::len_utf8),
    }
}

/// Returns the bytes of `after`, the characters after a place, that Ctrl+Right passes: the rest of the word or punctuation run, then spaces. At the end of a
/// line it is the line break.
pub fn word_step_after(after: impl Iterator<Item = char>) -> usize {
    let mut after = after.peekable();
    if after.peek().is_some_and(|first| class_of(*first) == CharacterClass::LineBreak) { character_length_after(after) } else { word_length_after(after) }
}

/// Returns the bytes of `after`, the characters after a place, that Ctrl+Delete deletes: the rest of the word or punctuation run, then spaces. At the end of a
/// line it is the line break and the spaces the next line starts with (EDITOR-065).
pub fn word_deletion_length_after(after: impl Iterator<Item = char>) -> usize {
    let mut after = after.peekable();
    let line_break = match after.next_if(|first| class_of(*first) == CharacterClass::LineBreak) {
        None => return word_length_after(after),
        Some('\r') if after.next_if_eq(&'\n').is_some() => 2,
        Some(character) => character.len_utf8(),
    };
    let indentation: usize = after.take_while(|character| class_of(*character) == CharacterClass::Space).map(char::len_utf8).sum();
    indentation.saturating_add(line_break)
}

/// Returns the bytes of `before`, the characters before a place from the nearest one on, that Ctrl+Backspace deletes: spaces, then the word or punctuation run.
/// At the start of a line it is the line break before it and the same at the end of the line before (EDITOR-065).
pub fn word_deletion_length_before(before: impl Iterator<Item = char>) -> usize {
    let mut before = before.peekable();
    let line_break = match before.next_if(|first| class_of(*first) == CharacterClass::LineBreak) {
        None => 0,
        Some('\n') if before.next_if_eq(&'\r').is_some() => 2,
        Some(character) => character.len_utf8(),
    };
    word_length_before(before).saturating_add(line_break)
}

/// Returns the bytes of `before`, the characters before a place from the nearest one on, that Ctrl+Left passes: spaces, then the word or punctuation
/// run. At the start of a line it is the line break before it.
pub fn word_step_before(before: impl Iterator<Item = char>) -> usize {
    let mut before = before.peekable();
    if before.peek().is_some_and(|first| class_of(*first) == CharacterClass::LineBreak) { character_length_before(before) } else { word_length_before(before) }
}

/// Returns the bytes of the spaces and tabs that `line` starts with.
pub(crate) fn indentation_length(line: impl Iterator<Item = char>) -> usize {
    line.take_while(|character| *character == ' ' || *character == '\t').map(char::len_utf8).sum()
}

/// Returns the byte in `line` that Home goes to from the byte `caret`: the first character that is not blank, or the start when the caret is there already.
pub fn home_offset(line: impl Iterator<Item = char>, caret: usize) -> usize {
    let indentation = indentation_length(line);
    if caret == indentation { 0 } else { indentation }
}

#[cfg(test)]
#[path = "../tests/unit/caret_steps.rs"]
mod tests;
