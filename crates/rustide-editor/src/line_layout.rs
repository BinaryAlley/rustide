//! The [`LineLayout`] type.

use std::ops::Range;

use rustide_text::ByteOffset;

use crate::{ColumnLayout, Placeholder, visual_columns::CONTROL_CHARACTER};

/// How one line is drawn: how many columns each of its characters takes, and at which of its places another name is drawn than the one that stands there
/// (RENAME-011). [`crate::EditorModel::line_layout`] returns that of a line of an editor. A [`ColumnLayout`] alone is one without such names.
#[derive(Debug, Clone, Copy)]
pub struct LineLayout<'names> {
    /// How many columns the characters take.
    characters: ColumnLayout,
    /// The names, unless the line has none.
    names: Option<NamesOnLine<'names>>,
}

/// The places on a line where another name is drawn.
#[derive(Debug, Clone, Copy)]
struct NamesOnLine<'names> {
    /// Where the line begins.
    line_start: usize,
    /// The places in the text, in order.
    places: &'names [Range<ByteOffset>],
    /// The name that is drawn.
    name: &'names str,
    /// How many columns it takes.
    columns: usize,
}

impl<'names> LineLayout<'names> {
    /// Creates the layout of the line that begins at `line_start`, with `name`, which takes `columns`, drawn at `places` on it.
    pub(crate) const fn with_names(
        characters: ColumnLayout,
        line_start: ByteOffset,
        places: &'names [Range<ByteOffset>],
        name: &'names str,
        columns: usize,
    ) -> Self {
        let names = if places.is_empty() { None } else { Some(NamesOnLine { line_start: line_start.get(), places, name, columns }) };
        Self { characters, names }
    }

    /// Returns how many columns the characters take that are drawn themselves.
    pub const fn characters(self) -> ColumnLayout {
        self.characters
    }

    /// Returns whether another name is drawn at a place of the line.
    pub(crate) const fn has_names(self) -> bool {
        self.names.is_some()
    }

    /// Returns what is drawn in place of `character`, which is `offset` bytes from the start of the line, or `None` when it is drawn itself or belongs to a
    /// name that is not.
    pub fn placeholder_at(self, offset: usize, character: char) -> Option<Placeholder> {
        self.characters.placeholder_of(character).filter(|_| self.name_at(offset).is_none())
    }

    /// Returns the bytes of the line whose name is not drawn and has the byte `offset` in it, if there is one.
    pub fn name_at(self, offset: usize) -> Option<Range<usize>> {
        let names = self.names?;
        let in_text = names.line_start.saturating_add(offset);
        let place = names.places.get(names.places.partition_point(|place| place.end.get() <= in_text))?;
        (place.start.get() <= in_text).then(|| place.start.get().saturating_sub(names.line_start)..place.end.get().saturating_sub(names.line_start))
    }

    /// Returns how many columns the name takes that is drawn.
    pub(crate) fn name_columns(self) -> usize {
        self.names.map_or(0, |names| names.columns)
    }

    /// Returns the letters of the name that is drawn, one for each column.
    pub(crate) fn name_letters(self) -> impl Iterator<Item = char> + 'names {
        let name = self.names.map_or("", |names| names.name);
        name.chars().map(|letter| if letter.is_control() { CONTROL_CHARACTER } else { letter })
    }
}

impl From<ColumnLayout> for LineLayout<'_> {
    fn from(characters: ColumnLayout) -> Self {
        Self { characters, names: None }
    }
}

impl From<usize> for LineLayout<'_> {
    fn from(tab_size: usize) -> Self {
        ColumnLayout::from(tab_size).into()
    }
}

#[cfg(test)]
#[path = "../tests/unit/line_layout.rs"]
mod tests;
