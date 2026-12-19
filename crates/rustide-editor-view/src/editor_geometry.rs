//! The [`EditorGeometry`] type.

use rustide_editor::{DisplayRow, EditorSettings, ZoomLevel};
use rustide_theme::ThemeMetrics;

/// Where the editor draws its margins, rows and columns at a zoom, in pixels from the editor's top left corner. Every
/// length but the scroll bar's scales with the zoom (EDITOR-043).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct EditorGeometry {
    /// The height of a row.
    pub(crate) line_height: f32,
    /// The width of a character cell.
    pub(crate) character_width: f32,
    /// The right edge of the indicator margin (EDITOR-003).
    pub(crate) indicator_right: f32,
    /// Where the line numbers end, right-aligned (EDITOR-004).
    pub(crate) line_numbers_right: f32,
    /// The left edge of the change mark column (EDITOR-007).
    pub(crate) change_mark_left: f32,
    /// The width of the change mark column.
    pub(crate) change_mark_width: f32,
    /// The left edge of the outlining margin (EDITOR-010).
    pub(crate) outlining_left: f32,
    /// The center line of the outlining glyphs.
    pub(crate) outlining_center: f32,
    /// The left edge of the text area.
    pub(crate) text_left: f32,
    /// The zoom factor.
    pub(crate) scale: f32,
}

/// The part of the editor a horizontal position falls in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EditorArea {
    /// The indicator margin and the line numbers: clicking there does nothing yet.
    Numbers,
    /// The selection margin: clicking selects lines (EDITOR-009).
    SelectionMargin,
    /// The outlining margin: clicking a glyph collapses or expands its region (EDITOR-014).
    Outlining,
    /// The text.
    Text,
}

impl EditorGeometry {
    /// Returns the geometry at `zoom` for a text of `line_count` lines, whose characters are `character_width` wide at
    /// that zoom.
    pub(crate) fn new(metrics: &ThemeMetrics, settings: &EditorSettings, zoom: ZoomLevel, character_width: f32, line_count: usize) -> Self {
        let scale = zoom.factor();
        let scaled = |length: f32| length * scale;
        let indicator_right = scaled(metrics.editor_indicator_margin.get());
        let digits = line_count.max(1).ilog10().saturating_add(1).max(4);
        let numbers_width = if settings.should_show_line_numbers {
            scaled(metrics.editor_line_number_leading.get()) + character_width * to_float(usize::try_from(digits).unwrap_or(usize::MAX))
        } else {
            0.0
        };
        let line_numbers_right = indicator_right + numbers_width;
        let change_mark_left = line_numbers_right + scaled(metrics.editor_line_number_gap.get());
        let change_mark_width = scaled(metrics.editor_change_mark_width.get());
        let outlining_left = change_mark_left + change_mark_width;
        let outlining_width = if settings.should_show_outlining { scaled(metrics.editor_outlining_margin.get()) } else { 0.0 };
        let text_left = outlining_left + outlining_width + scaled(metrics.editor_text_inset.get());
        Self {
            line_height: scaled(metrics.editor_line_height.get()).round().max(1.0),
            character_width: character_width.max(1.0),
            indicator_right,
            line_numbers_right,
            change_mark_left,
            change_mark_width,
            outlining_left,
            outlining_center: outlining_left + outlining_width / 2.0,
            text_left,
            scale,
        }
    }

    /// Returns the area `x` falls in.
    pub(crate) fn area_at(&self, x: f32) -> EditorArea {
        if x >= self.text_left {
            EditorArea::Text
        } else if x >= self.outlining_left {
            EditorArea::Outlining
        } else if x >= self.line_numbers_right {
            EditorArea::SelectionMargin
        } else {
            EditorArea::Numbers
        }
    }

    /// Returns the row at `y` when the view is scrolled `scroll_top` rows down.
    pub(crate) fn row_at(&self, y: f32, scroll_top: f32) -> DisplayRow {
        DisplayRow::new(to_count(y / self.line_height + scroll_top))
    }

    /// Returns the column boundary nearest to `x` when the view is scrolled `scroll_left` columns right.
    pub(crate) fn column_at(&self, x: f32, scroll_left: f32) -> usize {
        to_count(((x - self.text_left) / self.character_width + scroll_left).round())
    }

    /// Returns the left edge of `column` when the view is scrolled `scroll_left` columns right.
    pub(crate) fn x_of_column(&self, column: f32, scroll_left: f32) -> f32 {
        self.text_left + (column - scroll_left) * self.character_width
    }

    /// Returns the top of `row` when the view is scrolled `scroll_top` rows down.
    pub(crate) fn y_of_row(&self, row: DisplayRow, scroll_top: f32) -> f32 {
        (to_float(row.get()) - scroll_top) * self.line_height
    }

    /// Returns how many whole rows fit in `height`, at least one.
    pub(crate) fn rows_in(&self, height: f32) -> usize {
        to_count((height / self.line_height).floor()).max(1)
    }

    /// Returns how many whole columns of text fit in `width`, at least one.
    pub(crate) fn columns_in(&self, width: f32) -> usize {
        to_count(((width - self.text_left) / self.character_width).floor()).max(1)
    }
}

/// The shortest the vertical scroll bar's thumb gets, so it can still be grabbed.
const MINIMUM_THUMB: f32 = 16.0;

/// The shortest the horizontal scroll bar's thumb gets, so it can still be seen in a narrow editor.
const MINIMUM_HORIZONTAL_THUMB: f32 = 8.0;

/// Returns the top and height of the vertical scroll bar's thumb in a track `track` tall, for a view scrolled
/// `scroll_top` rows down showing `visible` of `rows` rows. The last row can scroll to the top (EDITOR-029), so the
/// content is `rows + visible - 1` rows tall.
pub(crate) fn vertical_thumb(scroll_top: f32, rows: usize, visible: usize, track: f32) -> (f32, f32) {
    let track = track.max(0.0);
    let content = to_float(rows.saturating_add(visible).saturating_sub(1).max(1));
    let height = (to_float(visible) / content * track).max(MINIMUM_THUMB).min(track);
    let last = to_float(rows.saturating_sub(1));
    let top = if last > 0.0 { (scroll_top / last).clamp(0.0, 1.0) * (track - height) } else { 0.0 };
    (top, height)
}

/// Returns the left edge and width of the horizontal scroll bar's thumb in a track `track` wide, for a view scrolled `scroll_left` columns right showing
/// `visible` of `columns` columns. The thumb is never outside the track, however narrow that is, so in an editor without room for any it has no width.
pub(crate) fn horizontal_thumb(scroll_left: f32, columns: f32, visible: f32, track: f32) -> (f32, f32) {
    let track = track.max(0.0);
    let columns = columns.max(1.0);
    let width = (visible / columns * track).max(MINIMUM_HORIZONTAL_THUMB).min(track);
    let left = (scroll_left / columns * track).min(track - width).max(0.0);
    (left, width)
}

/// Returns the top and height of the thumb in a track `track` tall beside a list whose first visible row is `first` and that shows `visible` of `rows` rows.
/// The thumb is at least `minimum` tall, but never taller than the track or outside it.
pub(crate) fn row_thumb(first: usize, rows: usize, visible: usize, track: f32, minimum: f32) -> (f32, f32) {
    let track = track.max(0.0);
    let height = (track * to_float(visible) / to_float(rows.max(1))).max(minimum).min(track);
    let top = (track - height) * to_float(first) / to_float(rows.saturating_sub(visible).max(1));
    (top.min(track - height).max(0.0), height)
}

/// Returns the rows to scroll down so the thumb's top is at `thumb_top`, the inverse of [`vertical_thumb`].
pub(crate) fn scroll_for_thumb(thumb_top: f32, rows: usize, visible: usize, track: f32) -> f32 {
    let (_, height) = vertical_thumb(0.0, rows, visible, track);
    let room = track - height;
    if room <= 0.0 { 0.0 } else { (thumb_top / room).clamp(0.0, 1.0) * to_float(rows.saturating_sub(1)) }
}

/// Returns `value` as a count: negative and not-a-number values give 0, and values too large give the largest count.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "a float cast to an integer saturates, and negative and not-a-number values are handled before it"
)]
pub(crate) fn to_count(value: f32) -> usize {
    if value.is_nan() || value <= 0.0 { 0 } else { value as usize }
}

/// Returns `count` as a float; counts of rows and columns stay far below where floats lose whole numbers.
#[expect(clippy::cast_precision_loss, reason = "row and column counts stay far below 2^24, where floats stop being exact")]
pub(crate) const fn to_float(count: usize) -> f32 {
    count as f32
}

#[cfg(test)]
#[path = "../tests/unit/editor_geometry.rs"]
mod tests;
