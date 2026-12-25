//! The colors of the brackets by how deep they are nested (BRACKET-020 to BRACKET-023 in specs/editor/brackets.md).

use std::ops::Range;

use rustide_editor::{BracketLevel, EditorModel, shown_characters_from};
use rustide_text::{ByteOffset, LineIndex};
use rustide_theme::{ThemeColor, ThemeColors};

use crate::{
    EditorView,
    editor_frame::{EditorFrame, FrameRow, Viewport},
    editor_geometry::EditorGeometry,
    followed_settings::EditorSwitch,
};

impl EditorView {
    /// Returns the columns of `frame` whose text has another color than its own, each with the number of its line, the later over the earlier: those of
    /// brackets by their level, and over them those of marks (BRACKET-023). `frame` shows `model` at the place `(geometry, viewport)`.
    pub(crate) fn text_colors(
        &self,
        model: &EditorModel,
        frame: &EditorFrame,
        (geometry, viewport): (&EditorGeometry, Viewport),
        colors: &ThemeColors,
    ) -> Vec<(usize, Range<usize>, ThemeColor)> {
        let mut text_colors = self.bracket_colors(model, frame, geometry.columns_in(viewport.width).saturating_add(2), colors);
        text_colors.extend(self.marks.text_colors(model, frame, (geometry, viewport), colors));
        text_colors
    }

    /// Returns the columns of `frame` with the color of a bracket's level, of each line at most `column_count` columns, each with the number of its line; none
    /// while the setting is off (BRACKET-030). `frame` shows `model`.
    fn bracket_colors(&self, model: &EditorModel, frame: &EditorFrame, column_count: usize, colors: &ThemeColors) -> Vec<(usize, Range<usize>, ThemeColor)> {
        let is_on = self.followed_settings.is_on(EditorSwitch::BracePairColorization);
        if is_on { colored_columns(model, frame, column_count, colors) } else { Vec::new() }
    }
}

/// Does what [`EditorView::bracket_colors`] does while the setting is on. Only the characters in the frame are looked at (BRACKET-031).
fn colored_columns(model: &EditorModel, frame: &EditorFrame, column_count: usize, colors: &ThemeColors) -> Vec<(usize, Range<usize>, ThemeColor)> {
    // The name of a collapsed region stands in the place of its line, whose text is not drawn then.
    let rows: Vec<_> = frame.rows.iter().filter(|row| !row.text.is_empty()).filter_map(|row| Some((row, row.first_character?))).collect();
    // Every column has one character at most, which has four bytes at most.
    let most_bytes = column_count.saturating_add(1).saturating_mul(4);
    let line_of = |row: &FrameRow| LineIndex::new(row.number.saturating_sub(1));
    let parts: Vec<_> = rows.iter().map(|(row, (offset, _))| (line_of(row), *offset..offset.saturating_add(most_bytes))).collect();
    let levels = model.brackets().levels_on(&parts);
    let mut remaining = levels.as_slice();
    let snapshot = model.snapshot();
    let mut colored = Vec::new();
    for (row, (first_offset, first_column)) in rows {
        let line = line_of(row);
        let (of_line, others) = remaining.split_at(remaining.partition_point(|bracket| bracket.line <= line));
        remaining = others;
        let (Some(start), Some(end), false) = (snapshot.line_start(line), snapshot.line_end(line), of_line.is_empty()) else { continue };
        let mut offset = first_offset;
        let characters = snapshot.chars_after(ByteOffset::new(start.get().saturating_add(first_offset))).map(move |character| {
            let place = offset;
            offset = offset.saturating_add(character.len_utf8());
            (place, character)
        });
        let in_line = characters.take_while(|(place, _)| start.get().saturating_add(*place) < end.get());
        let columns = row.first_column..row.first_column.saturating_add(column_count);
        let mut brackets = of_line.iter().peekable();
        for character in shown_characters_from(in_line, first_column, columns, model.settings().column_layout()) {
            while brackets.next_if(|bracket| bracket.offset < character.offset).is_some() {}
            if let Some(color) = brackets.next_if(|bracket| bracket.offset == character.offset).and_then(|bracket| color_of(bracket, colors)) {
                colored.push((row.number, character.column..character.column.saturating_add(character.count), color));
            }
        }
    }
    colored
}

/// Returns the color of `bracket`: that of its level, where the first one follows the last again.
fn color_of(bracket: &BracketLevel, colors: &ThemeColors) -> Option<ThemeColor> {
    colors.bracket_levels.get(bracket.level.checked_rem(colors.bracket_levels.len())?).copied()
}

#[cfg(test)]
#[path = "../tests/unit/bracket_colors.rs"]
mod tests;
