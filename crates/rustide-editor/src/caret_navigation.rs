//! Where caret movements land in a text, and the visual columns that up and down keep.

use rustide_text::{ByteOffset, LineIndex, TextSnapshot};

/// What kind of character a character is, for moving and selecting by word.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum CharacterClass {
    /// Letters, digits and underscores.
    Word,
    /// Spaces and tabs.
    Space,
    /// Line breaks.
    LineBreak,
    /// Everything else.
    Punctuation,
}

/// Returns the class of `character`.
fn class_of(character: char) -> CharacterClass {
    match character {
        '\n' | '\r' => CharacterClass::LineBreak,
        character if character.is_whitespace() => CharacterClass::Space,
        character if character.is_alphanumeric() || character == '_' => CharacterClass::Word,
        _ => CharacterClass::Punctuation,
    }
}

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
    let mut position = offset.get();
    let mut characters = snapshot.chars_after(offset).peekable();
    if class_of(first) != CharacterClass::Space {
        while let Some(character) = characters.next_if(|character| class_of(*character) == class_of(first)) {
            position = position.saturating_add(character.len_utf8());
        }
    }
    while let Some(character) = characters.next_if(|character| class_of(*character) == CharacterClass::Space) {
        position = position.saturating_add(character.len_utf8());
    }
    ByteOffset::new(position)
}

/// Returns the start of the word to the left of `offset`: back past spaces, then past the word or punctuation run. At
/// the start of a line it is the end of the line before.
pub(crate) fn word_left(snapshot: &TextSnapshot, offset: ByteOffset) -> ByteOffset {
    let Some(first) = snapshot.character_before(offset) else { return offset };
    if class_of(first) == CharacterClass::LineBreak {
        return previous_boundary(snapshot, offset);
    }
    let mut position = offset.get();
    let mut characters = snapshot.chars_before(offset).peekable();
    while let Some(character) = characters.next_if(|character| class_of(*character) == CharacterClass::Space) {
        position = position.saturating_sub(character.len_utf8());
    }
    if let Some(run_class) = characters.peek().map(|character| class_of(*character)).filter(|class| *class != CharacterClass::LineBreak) {
        while let Some(character) = characters.next_if(|character| class_of(*character) == run_class) {
            position = position.saturating_sub(character.len_utf8());
        }
    }
    ByteOffset::new(position)
}

/// Returns the run of word, punctuation or space characters around `offset` on its line, as double-clicking selects.
pub(crate) fn word_around(snapshot: &TextSnapshot, offset: ByteOffset) -> (ByteOffset, ByteOffset) {
    let after = snapshot.character_after(offset).filter(|character| class_of(*character) != CharacterClass::LineBreak);
    let Some(class) = after.or_else(|| snapshot.character_before(offset)).map(class_of).filter(|class| *class != CharacterClass::LineBreak) else {
        return (offset, offset);
    };
    let length_before: usize = snapshot.chars_before(offset).take_while(|character| class_of(*character) == class).map(char::len_utf8).sum();
    let length_after: usize = snapshot.chars_after(offset).take_while(|character| class_of(*character) == class).map(char::len_utf8).sum();
    (ByteOffset::new(offset.get().saturating_sub(length_before)), ByteOffset::new(offset.get().saturating_add(length_after)))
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
    snapshot.text_in(start..snapshot.floor_to_character(offset).max(start)).map_or(0, |before| columns_of(&before, tab_size))
}

/// Returns the offset on `line` closest to visual column `column`, not past the line's end.
pub fn offset_at_visual_column(snapshot: &TextSnapshot, line: LineIndex, column: usize, tab_size: usize) -> ByteOffset {
    let start = snapshot.line_start(line).unwrap_or_default();
    let Some(text) = snapshot.line_text(line) else { return start };
    let mut current = 0_usize;
    let mut position = start.get();
    for character in text.chars() {
        let next = advance(current, character, tab_size);
        if next > column {
            if column.saturating_sub(current) > next.saturating_sub(column) {
                position = position.saturating_add(character.len_utf8());
            }
            break;
        }
        current = next;
        position = position.saturating_add(character.len_utf8());
    }
    ByteOffset::new(position)
}

/// Returns the visual columns `text` spans from a line's start.
fn columns_of(text: &str, tab_size: usize) -> usize {
    text.chars().fold(0, |column, character| advance(column, character, tab_size))
}

/// Returns the column after `character` drawn at `column`.
fn advance(column: usize, character: char, tab_size: usize) -> usize {
    if character == '\t' {
        let size = tab_size.max(1);
        column.saturating_add(size).saturating_sub(column % size)
    } else {
        column.saturating_add(1)
    }
}

#[cfg(test)]
#[path = "../tests/unit/caret_navigation.rs"]
mod tests;
