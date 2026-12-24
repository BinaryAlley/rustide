//! The placeholders of characters that cannot be seen (INVISCHAR-010, INVISCHAR-011 and INVISCHAR-020 in specs/editor/invisible-characters.md): where they are
//! in a frame, painting their boxes, and the state. Their letters are part of the text of the rows.

use std::ops::Range;

use gpui::{BorderStyle, Bounds, Pixels, Window, outline, px, size};
use rustide_editor::{ColumnLayout, DisplayRow, EditorModel, Placeholder, shown_characters, text_columns};
use rustide_text::LineIndex;
use rustide_theme::{ThemeColor, ThemeColors};
use rustide_user_interface::to_color;
use serde_json::{Value, json};

use crate::{
    EditorView,
    editor_frame::{EditorFrame, FrameRectangle, Viewport},
    editor_geometry::{EditorGeometry, to_float},
};

/// How far a box stays away from the top and the bottom of its row, so that those of two rows do not touch.
const BOX_INSET: f32 = 1.0;

/// A placeholder in a line.
#[derive(Debug, Clone, PartialEq, Eq)]
struct PlacedPlaceholder {
    /// Where its character is, in bytes from the start of the line.
    offset: usize,
    /// The columns it takes.
    columns: Range<usize>,
    /// The placeholder.
    placeholder: Placeholder,
}

/// Returns the placeholders of `text`, a line laid out as `layout` says, that reach into `columns`.
fn placeholders_on(text: &str, columns: Range<usize>, layout: ColumnLayout) -> Vec<PlacedPlaceholder> {
    let mut placed: Vec<PlacedPlaceholder> = Vec::new();
    if text.is_ascii() {
        return placed;
    }
    let first_column = columns.start;
    for shown in shown_characters(text, columns, layout) {
        // A placeholder is shown as one character for each of its letters.
        if placed.last().is_some_and(|last| last.offset == shown.offset) {
            continue;
        }
        let character = text.get(shown.offset..).and_then(|rest| rest.chars().next());
        let Some(placeholder) = character.and_then(|found| layout.placeholder_of(found)) else { continue };
        // One that begins left of the columns is shown from there on.
        let start = if shown.column == first_column { text_columns(text.get(..shown.offset).unwrap_or_default(), layout) } else { shown.column };
        placed.push(PlacedPlaceholder { offset: shown.offset, columns: start..start.saturating_add(placeholder.columns()), placeholder });
    }
    placed
}

/// Returns `text`, laid out as `layout` says, with the codes of its placeholders in it, for what shows it outside its line (INVISCHAR-033).
pub(crate) fn with_codes(text: &str, layout: ColumnLayout) -> String {
    text.chars().fold(String::with_capacity(text.len()), |mut shown, character| {
        match layout.placeholder_of(character) {
            Some(placeholder) => shown.push_str(&placeholder.code()),
            None => shown.push(character),
        }
        shown
    })
}

/// The placeholders in a frame.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct FramePlaceholders {
    /// The box of each.
    pub(crate) boxes: Vec<FrameRectangle>,
    /// The columns of each, with the number of its line and the color of its letters, as the painter takes them.
    pub(crate) text_colors: Vec<(usize, Range<usize>, ThemeColor)>,
}

/// Returns the placeholders of `model` in `frame`, which shows it by `geometry` in `viewport`, with the letters in the color that `colors` has for them.
pub(crate) fn placeholders_in(
    model: &EditorModel,
    frame: &EditorFrame,
    (geometry, viewport): (&EditorGeometry, Viewport),
    colors: &ThemeColors,
) -> FramePlaceholders {
    let snapshot = model.snapshot();
    let layout = model.settings().column_layout();
    let column_count = geometry.columns_in(viewport.width).saturating_add(2);
    let mut placeholders = FramePlaceholders::default();
    // The name of a collapsed region stands in the place of its line, whose text is not drawn then.
    for row in frame.rows.iter().filter(|row| !row.text.is_empty()) {
        let text = snapshot.line_text(LineIndex::new(row.number.saturating_sub(1))).unwrap_or_default();
        for placed in placeholders_on(&text, row.first_column..row.first_column.saturating_add(column_count), layout) {
            placeholders.boxes.push(FrameRectangle {
                left: geometry.x_of_column(to_float(placed.columns.start), viewport.scroll_left),
                top: row.top + BOX_INSET,
                width: to_float(placed.columns.len()) * geometry.character_width,
                height: geometry.line_height - 2.0 * BOX_INSET,
            });
            placeholders.text_colors.push((row.number, placed.columns, colors.character_placeholder));
        }
    }
    placeholders
}

/// Paints `boxes`, placed by `at`, around the letters of the placeholders.
pub(crate) fn paint_placeholder_boxes(boxes: &[FrameRectangle], colors: &ThemeColors, at: &impl Fn(f32, f32) -> gpui::Point<Pixels>, window: &mut Window) {
    for place in boxes {
        let bounds = Bounds::new(at(place.left, place.top), size(px(place.width), px(place.height)));
        window.paint_quad(outline(bounds, to_color(colors.character_placeholder), BorderStyle::Solid));
    }
}

impl EditorView {
    /// Returns the placeholders on the lines in view, for automation: the byte of the text where each character is, its line counted from 1, and its code
    /// (INVISCHAR-041).
    pub(crate) fn placeholders_state(&self, model: &EditorModel) -> Value {
        let (snapshot, display, layout) = (model.snapshot(), model.outlining().display_map(), model.settings().column_layout());
        let first_row = self.row_at_top().get();
        let rows = first_row..first_row.saturating_add(self.rows_below_top().saturating_add(1)).min(display.row_count());
        let mut listed = Vec::new();
        for line in rows.map(|row| display.line_of_row(DisplayRow::new(row))) {
            let (Some(text), Some(start)) = (snapshot.line_text(line), snapshot.line_start(line)) else { continue };
            listed.extend(placeholders_on(&text, 0..usize::MAX, layout).into_iter().map(|placed| {
                json!({ "offset": start.get().saturating_add(placed.offset), "line": line.get().saturating_add(1), "code": placed.placeholder.code() })
            }));
        }
        Value::Array(listed)
    }
}

#[cfg(test)]
#[path = "../tests/unit/placeholder_marks.rs"]
mod tests;
