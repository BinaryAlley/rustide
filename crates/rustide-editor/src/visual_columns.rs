//! Which columns the characters of a line take, and what is shown in them. A column is as wide as one character, and a tab reaches the next multiple of the tab
//! size. A name in whose place another one is drawn is one thing, which takes the columns of the other.

use std::{iter, ops::Range};

use crate::{ColumnLayout, LineLayout, Placeholder, ShownCharacter};

/// What is shown in place of a control character.
pub(crate) const CONTROL_CHARACTER: char = '\u{fffd}';

/// Returns the columns `text`, the start of a line laid out as `layout` says, spans.
pub fn text_columns<'names>(text: &str, layout: impl Into<LineLayout<'names>>) -> usize {
    let layout = layout.into();
    if layout.has_names() {
        return placed_characters(text.char_indices(), 0, layout).last().map_or(0, |placed| placed.columns.end);
    }
    text.chars().fold(0, |column, character| next_column(column, character, layout.characters()))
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
pub fn offset_at_column<'names>(text: &str, column: usize, layout: impl Into<LineLayout<'names>>) -> usize {
    for placed in placed_characters(text.char_indices(), 0, layout.into()) {
        if placed.columns.end > column {
            let is_nearer_to_end = column.saturating_sub(placed.columns.start) > placed.columns.end.saturating_sub(column);
            return if is_nearer_to_end { placed.bytes.end } else { placed.bytes.start };
        }
    }
    text.len()
}

/// Returns the characters of `text`, a line, that the columns `columns` show. A control character is shown as a replacement character and a tab as spaces, of
/// which only those in `columns` count. A character that has a placeholder in `layout` is shown as the letters of that, each at the byte of the character, and
/// a name with another one in its place as the letters of the other, each at the first byte of the name. What comes after these columns is not looked at.
pub fn shown_characters<'names>(text: &str, columns: Range<usize>, layout: impl Into<LineLayout<'names>>) -> impl Iterator<Item = ShownCharacter> {
    shown_characters_from(text.char_indices(), 0, columns, layout)
}

/// Does what [`shown_characters`] does for `characters` of a line, each with its byte in it, of which the first is drawn at `first_column`. So a part of a long
/// line can be shown without looking at what is before it.
pub fn shown_characters_from<'names>(
    characters: impl IntoIterator<Item = (usize, char)>,
    first_column: usize,
    columns: Range<usize>,
    layout: impl Into<LineLayout<'names>>,
) -> impl Iterator<Item = ShownCharacter> {
    let layout = layout.into();
    let end = columns.end;
    let placed = placed_characters(characters, first_column, layout);
    let in_view = placed.take_while(move |placed| placed.columns.start < end).filter(move |placed| placed.columns.end > columns.start);
    in_view.flat_map(move |PlacedCharacter { bytes, character, columns: taken, is_name }| {
        let offset = bytes.start;
        let placeholder = if is_name { None } else { layout.characters().placeholder_of(character) };
        let name = iter::once(layout).filter(move |_| is_name).flat_map(LineLayout::name_letters);
        let letters = placeholder.into_iter().flat_map(Placeholder::glyphs).chain(name).zip(taken.clone());
        let letters_in_view = letters.filter(move |(_, place)| (columns.start..columns.end).contains(place));
        let first = taken.start.max(columns.start);
        let itself = (placeholder.is_none() && !is_name).then(|| match character {
            '\t' => ShownCharacter { offset, column: first, glyph: ' ', count: taken.end.saturating_sub(first) },
            control if control.is_control() => ShownCharacter { offset, column: first, glyph: CONTROL_CHARACTER, count: 1 },
            glyph => ShownCharacter { offset, column: first, glyph, count: 1 },
        });
        letters_in_view.map(move |(glyph, place)| ShownCharacter { offset, column: place, glyph, count: 1 }).chain(itself)
    })
}

/// A character of a line, or a whole name in whose place another one is drawn, where it is drawn.
struct PlacedCharacter {
    /// Its bytes in the line.
    bytes: Range<usize>,
    /// The character, the first one of a name.
    character: char,
    /// The columns that it takes, none for a name with an empty one in its place.
    columns: Range<usize>,
    /// Whether it is such a name.
    is_name: bool,
}

/// Returns `characters` of a line, each with its byte in it, of which the first is drawn at `first_column`, with the columns that they take as `layout` says.
fn placed_characters(
    characters: impl IntoIterator<Item = (usize, char)>,
    first_column: usize,
    layout: LineLayout<'_>,
) -> impl Iterator<Item = PlacedCharacter> {
    let mut column = first_column;
    let mut name_end = 0_usize;
    characters.into_iter().filter_map(move |(offset, character)| {
        // The rest of a name takes no columns of its own.
        if offset < name_end {
            return None;
        }
        let start = column;
        let name = if layout.has_names() { layout.name_at(offset) } else { None };
        if let Some(name) = name {
            name_end = name.end;
            column = column.saturating_add(layout.name_columns());
            return Some(PlacedCharacter { bytes: name, character, columns: start..column, is_name: true });
        }
        column = next_column(column, character, layout.characters());
        Some(PlacedCharacter { bytes: offset..offset.saturating_add(character.len_utf8()), character, columns: start..column, is_name: false })
    })
}

#[cfg(test)]
#[path = "../tests/unit/visual_columns.rs"]
mod tests;
