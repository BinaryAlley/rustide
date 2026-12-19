//! Which columns the characters of a line take, and what is shown in them. A column is as wide as one character, and a tab reaches the next multiple of the tab
//! size.

use std::ops::Range;

use crate::ShownCharacter;

/// What is shown in place of a control character.
const CONTROL_CHARACTER: char = '\u{fffd}';

/// Returns the columns `text` spans from a line's start.
pub fn text_columns(text: &str, tab_size: usize) -> usize {
    text.chars().fold(0, |column, character| next_column(column, character, tab_size))
}

/// Returns the column after `character` drawn at `column`.
pub fn next_column(column: usize, character: char, tab_size: usize) -> usize {
    if character == '\t' {
        let size = tab_size.max(1);
        column.saturating_add(size).saturating_sub(column % size)
    } else {
        column.saturating_add(1)
    }
}

/// Returns the byte in `text`, a line, before which the character nearest to column `column` starts: the line's length past its end.
pub fn offset_at_column(text: &str, column: usize, tab_size: usize) -> usize {
    let mut current = 0_usize;
    for (position, character) in text.char_indices() {
        let next = next_column(current, character, tab_size);
        if next > column {
            let is_nearer_to_end = column.saturating_sub(current) > next.saturating_sub(column);
            return if is_nearer_to_end { position.saturating_add(character.len_utf8()) } else { position };
        }
        current = next;
    }
    text.len()
}

/// Returns the characters of `text`, a line, that the columns `columns` show. A control character is shown as a replacement character and a tab as spaces, of
/// which only those in `columns` count. What comes after these columns is not looked at.
pub fn shown_characters(text: &str, columns: Range<usize>, tab_size: usize) -> impl Iterator<Item = ShownCharacter> {
    let mut column = 0_usize;
    let placed = text.char_indices().map(move |(offset, character)| {
        let start = column;
        column = next_column(column, character, tab_size);
        (offset, character, start..column)
    });
    placed.take_while(move |(_, _, taken)| taken.start < columns.end).filter(move |(_, _, taken)| taken.end > columns.start).map(
        move |(offset, character, taken)| {
            let first = taken.start.max(columns.start);
            match character {
                '\t' => ShownCharacter { offset, column: first, glyph: ' ', count: taken.end.saturating_sub(first) },
                control if control.is_control() => ShownCharacter { offset, column: first, glyph: CONTROL_CHARACTER, count: 1 },
                glyph => ShownCharacter { offset, column: first, glyph, count: 1 },
            }
        },
    )
}

#[cfg(test)]
#[path = "../tests/unit/visual_columns.rs"]
mod tests;
