//! The [`ComparisonLine`] type: a line of a version of a file, as a comparison draws it.

use std::ops::Range;

use rustide_editor::{EditorSettings, shown_characters};

use crate::asked_question::is_disguising;

/// The most columns of a line that are drawn. Lines that are longer were not written by people.
const MOST_COLUMNS: usize = 2_000;

/// What stands at the end of a line that is not drawn to its end.
const ELLIPSIS: char = '\u{2026}';

/// What is drawn for a character that could make the line look like another one.
const REPLACEMENT: char = '\u{FFFD}';

/// A line as it is drawn: with spaces for tabs, and with a replacement for each character that could make it look like another one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ComparisonLine {
    /// The text that is drawn.
    pub(crate) text: String,
    /// For each character where it starts in the line and where in the drawn text, and last where both end.
    places: Vec<(usize, usize)>,
}

impl ComparisonLine {
    /// Returns how `line` is drawn.
    pub(crate) fn new(line: &str) -> Self {
        let mut shown = Self { text: String::new(), places: Vec::new() };
        for character in shown_characters(line, 0..MOST_COLUMNS.saturating_add(1), EditorSettings::default().tab_size) {
            shown.places.push((character.offset, shown.text.len()));
            if character.column >= MOST_COLUMNS {
                shown.text.push(ELLIPSIS);
                break;
            }
            let glyph = if is_disguising(character.glyph) { REPLACEMENT } else { character.glyph };
            shown.text.extend((0..character.count).map(|_| glyph));
        }
        shown.places.push((line.len(), shown.text.len()));
        shown
    }

    /// Returns where in the line the byte `shown` of the drawn text is.
    pub(crate) fn offset_in_line(&self, shown: usize) -> usize {
        let next = self.places.partition_point(|(_, start)| *start <= shown);
        next.checked_sub(1).and_then(|place| self.places.get(place)).map_or(0, |(offset, _)| *offset)
    }

    /// Returns which part of the drawn text `range` of the line is.
    pub(crate) fn drawn_range(&self, range: &Range<usize>) -> Range<usize> {
        let drawn = |offset: usize| {
            let next = self.places.partition_point(|(start, _)| *start < offset);
            self.places.get(next).or_else(|| self.places.last()).map_or(0, |(_, shown)| *shown)
        };
        drawn(range.start)..drawn(range.end)
    }
}

/// The first character of those that can be as wide as two others, such as the ones of East Asian scripts.
const FIRST_WIDE_CHARACTER: char = '\u{1100}';

/// Returns how many columns `line` takes at most when it is drawn.
pub(crate) fn drawn_columns(line: &str) -> usize {
    let shown = shown_characters(line, 0..MOST_COLUMNS.saturating_add(1), EditorSettings::default().tab_size);
    shown.map(|character| if character.glyph < FIRST_WIDE_CHARACTER { character.count } else { 2 }).sum()
}

#[cfg(test)]
#[path = "../tests/unit/comparison_line.rs"]
mod tests;
