//! Which columns the characters of a line take, and what is shown in them. A column is as wide as one character, and a tab reaches the next multiple of the tab
//! size.

use std::ops::Range;

use crate::{ColumnLayout, Placeholder, ShownCharacter};

/// What is shown in place of a control character.
const CONTROL_CHARACTER: char = '\u{fffd}';

/// Returns the columns `text`, laid out as `layout` says, spans from a line's start.
pub fn text_columns(text: &str, layout: impl Into<ColumnLayout>) -> usize {
    let layout = layout.into();
    text.chars().fold(0, |column, character| next_column(column, character, layout))
}

/// Returns the column after `character` drawn at `column`, laid out as `layout` says.
pub fn next_column(column: usize, character: char, layout: impl Into<ColumnLayout>) -> usize {
    let layout = layout.into();
    if character == '\t' {
        let size = layout.tab_size();
        column.saturating_add(size).saturating_sub(column % size)
    } else {
        column.saturating_add(layout.placeholder_of(character).map_or(1, Placeholder::columns))
    }
}

/// Returns the byte in `text`, a line, before which the character nearest to column `column` starts: the line's length past its end.
pub fn offset_at_column(text: &str, column: usize, layout: impl Into<ColumnLayout>) -> usize {
    let layout = layout.into();
    let mut current = 0_usize;
    for (position, character) in text.char_indices() {
        let next = next_column(current, character, layout);
        if next > column {
            let is_nearer_to_end = column.saturating_sub(current) > next.saturating_sub(column);
            return if is_nearer_to_end { position.saturating_add(character.len_utf8()) } else { position };
        }
        current = next;
    }
    text.len()
}

/// Returns the characters of `text`, a line, that the columns `columns` show. A control character is shown as a replacement character and a tab as spaces, of
/// which only those in `columns` count. A character that has a placeholder in `layout` is shown as the letters of that, each at the byte of the character. What
/// comes after these columns is not looked at.
pub fn shown_characters(text: &str, columns: Range<usize>, layout: impl Into<ColumnLayout>) -> impl Iterator<Item = ShownCharacter> {
    shown_characters_from(text.char_indices(), 0, columns, layout)
}

/// Does what [`shown_characters`] does for `characters` of a line, each with its byte in it, of which the first is drawn at `first_column`. So a part of a long
/// line can be shown without looking at what is before it.
pub fn shown_characters_from(
    characters: impl IntoIterator<Item = (usize, char)>,
    first_column: usize,
    columns: Range<usize>,
    layout: impl Into<ColumnLayout>,
) -> impl Iterator<Item = ShownCharacter> {
    let layout = layout.into();
    let mut column = first_column;
    let placed = characters.into_iter().map(move |(offset, character)| {
        let start = column;
        column = next_column(column, character, layout);
        (offset, character, start..column)
    });
    placed.take_while(move |(_, _, taken)| taken.start < columns.end).filter(move |(_, _, taken)| taken.end > columns.start).flat_map(
        move |(offset, character, taken)| {
            let placeholder = layout.placeholder_of(character);
            let letters = placeholder.into_iter().flat_map(Placeholder::glyphs).zip(taken.clone());
            let letters_in_view = letters.filter(move |(_, place)| (columns.start..columns.end).contains(place));
            let first = taken.start.max(columns.start);
            let itself = placeholder.is_none().then(|| match character {
                '\t' => ShownCharacter { offset, column: first, glyph: ' ', count: taken.end.saturating_sub(first) },
                control if control.is_control() => ShownCharacter { offset, column: first, glyph: CONTROL_CHARACTER, count: 1 },
                glyph => ShownCharacter { offset, column: first, glyph, count: 1 },
            });
            letters_in_view.map(move |(glyph, place)| ShownCharacter { offset, column: place, glyph, count: 1 }).chain(itself)
        },
    )
}

#[cfg(test)]
#[path = "../tests/unit/visual_columns.rs"]
mod tests;
