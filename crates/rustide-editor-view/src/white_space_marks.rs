//! The marks of spaces and tabs (INVISCHAR-001 to INVISCHAR-003 in specs/editor/invisible-characters.md): where they are in a frame, and painting them.

use gpui::{Bounds, PathBuilder, Pixels, Window, fill, point, px, size};
use rustide_editor::{EditorModel, shown_characters, text_columns};
use rustide_text::LineIndex;
use rustide_theme::{ThemeColors, ThemeMetrics};
use rustide_user_interface::to_color;

use crate::{
    editor_frame::{EditorFrame, FrameRectangle, Viewport},
    editor_geometry::{EditorGeometry, to_float},
};

/// The mark of a space or a tab.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct WhiteSpaceMark {
    /// The place that the character takes in its row.
    pub(crate) place: FrameRectangle,
    /// What it marks.
    pub(crate) kind: WhiteSpaceKind,
}

/// What a mark of white space marks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum WhiteSpaceKind {
    /// A space, which has a dot.
    Space,
    /// A tab, which has an arrow.
    Tab,
}

impl WhiteSpaceKind {
    /// Returns what `character` is, or `None` when it has no mark.
    const fn of(character: char) -> Option<Self> {
        match character {
            ' ' => Some(Self::Space),
            '\t' => Some(Self::Tab),
            _ => None,
        }
    }
}

/// Returns the marks of the spaces and tabs of `model` in `frame`, which shows it by `geometry` in `viewport`; none while white space is not shown.
pub(crate) fn white_space_in(model: &EditorModel, frame: &EditorFrame, (geometry, viewport): (&EditorGeometry, Viewport)) -> Vec<WhiteSpaceMark> {
    if !model.settings().invisible_characters.should_show_white_space {
        return Vec::new();
    }
    let snapshot = model.snapshot();
    let column_count = geometry.columns_in(viewport.width).saturating_add(2);
    let mut marks = Vec::new();
    // The name of a collapsed region stands in the place of its line, whose text is not drawn then.
    for row in frame.rows.iter().filter(|row| !row.text.is_empty()) {
        let line = LineIndex::new(row.number.saturating_sub(1));
        let (text, layout) = (snapshot.line_text(line).unwrap_or_default(), model.line_layout(line));
        for shown in shown_characters(&text, row.first_column..row.first_column.saturating_add(column_count), layout)
            .filter(|shown| layout.name_at(shown.offset).is_none())
        {
            let Some(kind) = text.get(shown.offset..).and_then(|rest| rest.chars().next()).and_then(WhiteSpaceKind::of) else { continue };
            // Of a tab that begins left of the view, only the part in view is shown.
            let first = if kind == WhiteSpaceKind::Tab && shown.column == row.first_column {
                text_columns(text.get(..shown.offset).unwrap_or_default(), layout)
            } else {
                shown.column
            };
            let end = shown.column.saturating_add(shown.count);
            let place = FrameRectangle {
                left: geometry.x_of_column(to_float(first), viewport.scroll_left),
                top: row.top,
                width: to_float(end.saturating_sub(first)) * geometry.character_width,
                height: geometry.line_height,
            };
            marks.push(WhiteSpaceMark { place, kind });
        }
    }
    marks
}

/// The sizes of the marks at a zoom.
#[derive(Debug, Clone, Copy)]
pub(crate) struct WhiteSpaceMetrics {
    /// The width and height of the dot of a space.
    dot: f32,
    /// How far the head of a tab's arrow reaches back, up and down from its tip.
    arrow_head: f32,
}

impl WhiteSpaceMetrics {
    /// Returns the sizes that `metrics` sets, at the zoom factor `scale`, never thinner than a pixel.
    pub(crate) fn new(metrics: &ThemeMetrics, scale: f32) -> Self {
        let scaled = |length: f32| (length * scale).max(1.0);
        Self { dot: scaled(metrics.editor_space_dot.get()), arrow_head: scaled(metrics.editor_tab_arrow_head.get()) }
    }
}

/// Paints `marks`, placed by `at`: a dot in the middle of each space, and an arrow over the width of each tab. All arrows are one path.
pub(crate) fn paint_white_space(
    marks: &[WhiteSpaceMark],
    metrics: WhiteSpaceMetrics,
    colors: &ThemeColors,
    at: &impl Fn(f32, f32) -> gpui::Point<Pixels>,
    window: &mut Window,
) {
    let color = to_color(colors.white_space_mark);
    let mut arrows = PathBuilder::stroke(px(1.0));
    let mut has_arrows = false;
    for WhiteSpaceMark { place, kind } in marks {
        let middle = place.top + place.height / 2.0;
        match kind {
            WhiteSpaceKind::Space => {
                let origin = at(place.left + (place.width - metrics.dot) / 2.0, middle - metrics.dot / 2.0);
                window.paint_quad(fill(Bounds::new(origin, size(px(metrics.dot), px(metrics.dot))), color));
            }
            WhiteSpaceKind::Tab => {
                has_arrows = true;
                let (start, tip) = (at(place.left + 1.0, middle), at(place.left + place.width - 1.0, middle));
                let head = px(metrics.arrow_head.min(place.width / 2.0));
                arrows.move_to(start);
                arrows.line_to(tip);
                arrows.move_to(point(tip.x - head, tip.y - head));
                arrows.line_to(tip);
                arrows.line_to(point(tip.x - head, tip.y + head));
            }
        }
    }
    if !has_arrows {
        return;
    }
    match arrows.build() {
        Ok(path) => window.paint_path(path, color),
        Err(error) => tracing::warn!(%error, "the arrows of tabs could not be built"),
    }
}

#[cfg(test)]
#[path = "../tests/unit/white_space_marks.rs"]
mod tests;
