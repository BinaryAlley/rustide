//! The [`EditorGeometry`] type.

use rustide_editor::{DisplayMap, DisplayRow, EditorModel, EditorSettings, LineSpacing, RowPlace, ZoomLevel};
use rustide_theme::ThemeMetrics;
use rustide_user_interface::ScrollThumb;
pub(crate) use rustide_user_interface::{to_count, to_float};

/// Where the editor draws its margins, rows and columns at a zoom, in pixels from the editor's top left corner. Every
/// length but the scroll bar's scales with the zoom (EDITOR-043).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct EditorGeometry {
    /// The height of a row.
    pub(crate) line_height: f32,
    /// The height of the part in the middle of a row that the text needs: all of it at the spacing 1.0 (LINESPACE-002).
    pub(crate) text_height: f32,
    /// The height of a reference hint between two rows (REFHINT-003).
    pub(crate) hint_height: f32,
    /// The width of a character cell.
    pub(crate) character_width: f32,
    /// The left edge of the indicator margin: 0, or the width of the margin with notes that is left of it (GITLINK-040).
    pub(crate) indicator_left: f32,
    /// The right edge of the indicator margin (EDITOR-003).
    pub(crate) indicator_right: f32,
    /// The left edge of the inheritance margin (INHERIT-001).
    pub(crate) inheritance_left: f32,
    /// The width of the inheritance margin where it has a strip of its own, or 0 (INHERIT-001, INHERIT-008).
    pub(crate) inheritance_width: f32,
    /// Where the inheritance margin is drawn, if at all (INHERIT-001, INHERIT-008).
    pub(crate) inheritance_place: InheritanceMarginPlace,
    /// Where the line numbers end, right-aligned (EDITOR-004).
    pub(crate) line_numbers_right: f32,
    /// The left edge of the change mark column (EDITOR-007).
    pub(crate) change_mark_left: f32,
    /// The width of the change mark column.
    pub(crate) change_mark_width: f32,
    /// The left edge of the strip with the check boxes of a feature's blocks, left of the outlining margin (MERGEEDITOR-030).
    pub(crate) box_strip_left: f32,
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
    /// The inheritance margin: clicking an icon opens its list (INHERIT-010).
    InheritanceMargin,
    /// The text.
    Text,
}

/// Where the inheritance margin is drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum InheritanceMarginPlace {
    /// Not shown, because its setting is off (INHERIT-008).
    Hidden,
    /// A strip of its own between the indicator margin and the line numbers (INHERIT-001).
    Separate,
    /// No strip of its own: the icons are centered in the indicator margin (INHERIT-008).
    Combined,
}

impl EditorGeometry {
    /// Returns the geometry at `zoom` for a text of `line_count` lines, whose characters are `character_width` wide at
    /// that zoom, with the inheritance margin as `inheritance` says.
    pub(crate) fn new(
        metrics: &ThemeMetrics,
        settings: &EditorSettings,
        zoom: ZoomLevel,
        character_width: f32,
        line_count: usize,
        inheritance: InheritanceMarginPlace,
    ) -> Self {
        let scale = zoom.factor();
        let scaled = |length: f32| length * scale;
        let indicator_right = scaled(metrics.editor_indicator_margin.get());
        let inheritance_left = indicator_right;
        let inheritance_width = if inheritance == InheritanceMarginPlace::Separate { scaled(metrics.editor_inheritance_margin.get()) } else { 0.0 };
        let digits = line_count.max(1).ilog10().saturating_add(1).max(4);
        let numbers_width = if settings.should_show_line_numbers {
            scaled(metrics.editor_line_number_leading.get()) + character_width * to_float(usize::try_from(digits).unwrap_or(usize::MAX))
        } else {
            0.0
        };
        let line_numbers_right = inheritance_left + inheritance_width + numbers_width;
        let change_mark_left = line_numbers_right + scaled(metrics.editor_line_number_gap.get());
        let change_mark_width = scaled(metrics.editor_change_mark_width.get());
        let outlining_left = change_mark_left + change_mark_width;
        let outlining_width = if settings.should_show_outlining { scaled(metrics.editor_outlining_margin.get()) } else { 0.0 };
        let text_left = outlining_left + outlining_width + scaled(metrics.editor_text_inset.get());
        let (line_height, hint_height) = heights(metrics, RowSize::new(zoom, settings.line_spacing));
        Self {
            line_height,
            text_height: heights(metrics, zoom.into()).0,
            hint_height,
            character_width: character_width.max(1.0),
            indicator_left: 0.0,
            indicator_right,
            inheritance_left,
            inheritance_width,
            inheritance_place: inheritance,
            line_numbers_right,
            change_mark_left,
            change_mark_width,
            box_strip_left: outlining_left,
            outlining_left,
            outlining_center: outlining_left + outlining_width / 2.0,
            text_left,
            scale,
        }
    }

    /// Returns this geometry without the indicator margin: everything right of it moves left by its width (EDITOR-003).
    pub(crate) fn without_indicator_margin(self) -> Self {
        let width = self.indicator_right;
        let moved = Self {
            indicator_right: 0.0,
            inheritance_left: self.inheritance_left - width,
            line_numbers_right: self.line_numbers_right - width,
            change_mark_left: self.change_mark_left - width,
            ..self
        };
        moved.with_outlining_moved_left(width)
    }

    /// Returns this geometry without the selection margin: the outlining margin and the text move left to the line numbers (EDITOR-009).
    pub(crate) fn without_selection_margin(self) -> Self {
        let width = self.outlining_left - self.line_numbers_right;
        Self { change_mark_left: self.line_numbers_right, change_mark_width: 0.0, ..self }.with_outlining_moved_left(width)
    }

    /// Returns this geometry with a margin for notes at the left edge, `width` wide before the zoom: everything else moves right (GITLINK-040).
    pub(crate) fn with_notes_margin(self, width: f32) -> Self {
        let width = width * self.scale;
        let moved = Self {
            indicator_left: self.indicator_left + width,
            indicator_right: self.indicator_right + width,
            inheritance_left: self.inheritance_left + width,
            line_numbers_right: self.line_numbers_right + width,
            change_mark_left: self.change_mark_left + width,
            ..self
        };
        moved.with_outlining_moved_left(-width)
    }

    /// Returns this geometry with a strip for check boxes left of the text, `width` wide before the zoom: the outlining margin and the text move right
    /// (MERGEEDITOR-030).
    pub(crate) fn with_box_strip(self, width: f32) -> Self {
        Self { box_strip_left: self.outlining_left, ..self }.with_outlining_moved_left(-width * self.scale)
    }

    /// Returns the width of the indicator margin, which is 0 when there is none.
    pub(crate) fn indicator_width(&self) -> f32 {
        self.indicator_right - self.indicator_left
    }

    /// Returns this geometry with the outlining margin and the text moved left by `width`.
    fn with_outlining_moved_left(self, width: f32) -> Self {
        Self { outlining_left: self.outlining_left - width, outlining_center: self.outlining_center - width, text_left: self.text_left - width, ..self }
    }

    /// Returns whether there is an indicator margin, in which marks have icons.
    pub(crate) fn has_indicator_margin(&self) -> bool {
        self.indicator_width() > 0.0
    }

    /// Returns whether there is a selection margin, in which changed lines have marks.
    pub(crate) fn has_selection_margin(&self) -> bool {
        self.change_mark_width > 0.0
    }

    /// Returns the area `x` falls in.
    pub(crate) fn area_at(&self, x: f32) -> EditorArea {
        if x >= self.text_left {
            EditorArea::Text
        } else if x >= self.outlining_left {
            EditorArea::Outlining
        } else if x >= self.line_numbers_right {
            EditorArea::SelectionMargin
        } else if self.inheritance_place == InheritanceMarginPlace::Separate && x >= self.inheritance_left && x < self.inheritance_left + self.inheritance_width
        {
            EditorArea::InheritanceMargin
        } else {
            EditorArea::Numbers
        }
    }

    /// Returns the left edge of an inheritance icon's box of side `side`, in pixels from the editor's left edge: at the
    /// left edge of its own margin, or centered in the indicator margin when combined (INHERIT-002, INHERIT-008).
    pub(crate) fn inheritance_icon_left(&self, side: f32) -> f32 {
        match self.inheritance_place {
            InheritanceMarginPlace::Separate => self.inheritance_left,
            InheritanceMarginPlace::Combined => self.indicator_left + (self.indicator_width() - side) / 2.0,
            InheritanceMarginPlace::Hidden => -side,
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

    /// Returns the column whose character cell `x` is in when the view is scrolled `scroll_left` columns right.
    pub(crate) fn column_under(&self, x: f32, scroll_left: f32) -> usize {
        to_count(((x - self.text_left) / self.character_width + scroll_left).floor())
    }

    /// Returns the left edge of `column` when the view is scrolled `scroll_left` columns right.
    pub(crate) fn x_of_column(&self, column: f32, scroll_left: f32) -> f32 {
        self.text_left + (column - scroll_left) * self.character_width
    }

    /// Returns the top of `row` when the view is scrolled `scroll_top` rows down.
    pub(crate) fn y_of_row(&self, row: DisplayRow, scroll_top: f32) -> f32 {
        (to_float(row.get()) - scroll_top) * self.line_height
    }

    /// Returns the top of `row` of `display`, below the hints and the row gap above it, when the view is scrolled `scroll_top` heights of a row down.
    pub(crate) fn y_of_shown_row(&self, display: &DisplayMap, row: DisplayRow, scroll_top: f32) -> f32 {
        let between_rows = to_float(display.hints_above(row)) * self.hint_height_in_rows() + to_float(display.gap_rows_above(row));
        self.y_of_row(row, scroll_top - between_rows)
    }

    /// Returns what of `display` is at `y` when the view is scrolled `scroll_top` heights of a row down.
    pub(crate) fn place_at(&self, display: &DisplayMap, y: f32, scroll_top: f32) -> RowPlace {
        let has_room = display.gap().is_some() || !display.rooms().is_empty() || display.compared_rows().is_some();
        if !has_room && display.hint_rows(DisplayRow::default()..DisplayRow::new(usize::MAX)).is_empty() {
            return RowPlace { row: self.row_at(y, scroll_top), is_in_hint: false };
        }
        display.place_at(y / self.line_height + scroll_top, self.hint_height_in_rows())
    }

    /// Returns how high a hint is, in heights of a row.
    pub(crate) fn hint_height_in_rows(&self) -> f32 {
        self.hint_height / self.line_height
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

/// What makes the rows of an editor higher or lower than the theme says.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct RowSize {
    /// How large everything is drawn.
    zoom: ZoomLevel,
    /// How much higher a row is than its text needs.
    spacing: LineSpacing,
}

impl RowSize {
    /// Returns the size of the rows at `zoom` with `spacing`.
    pub(crate) const fn new(zoom: ZoomLevel, spacing: LineSpacing) -> Self {
        Self { zoom, spacing }
    }

    /// Returns the size of the rows in which `model` is shown.
    pub(crate) const fn of(model: &EditorModel) -> Self {
        Self::new(model.zoom(), model.settings().line_spacing)
    }
}

impl From<ZoomLevel> for RowSize {
    fn from(zoom: ZoomLevel) -> Self {
        Self::new(zoom, LineSpacing::Single)
    }
}

/// Returns the heights of a row and of a hint at `size`, each rounded to whole pixels (REFHINT-003). The spacing makes only the row higher (LINESPACE-002).
fn heights(metrics: &ThemeMetrics, size: RowSize) -> (f32, f32) {
    let scaled = |length: f32, spacing: LineSpacing| (length * size.zoom.factor() * spacing.factor()).round().max(1.0);
    (scaled(metrics.editor_line_height.get(), size.spacing), scaled(metrics.editor_reference_hint_height.get(), LineSpacing::Single))
}

/// Returns how high a hint is at `size`, in heights of a row.
pub(crate) fn hint_height_in_rows(metrics: &ThemeMetrics, size: impl Into<RowSize>) -> f32 {
    let (line_height, hint_height) = heights(metrics, size.into());
    hint_height / line_height
}

/// Returns how many whole rows at `size` it takes to hold `height` pixels, at least one (PEEK-004).
pub(crate) fn rows_to_hold(height: f32, metrics: &ThemeMetrics, size: impl Into<RowSize>) -> usize {
    to_count((height / heights(metrics, size.into()).0).ceil()).max(1)
}

/// Returns how high `rows` rows are at `size`, in pixels.
pub(crate) fn height_of_rows(rows: usize, metrics: &ThemeMetrics, size: impl Into<RowSize>) -> f32 {
    to_float(rows) * heights(metrics, size.into()).0
}

/// The shortest the vertical scroll bar's thumb gets, so it can still be grabbed.
const MINIMUM_THUMB: f32 = 16.0;

/// The shortest the horizontal scroll bar's thumb gets, so it can still be seen in a narrow editor.
const MINIMUM_HORIZONTAL_THUMB: f32 = 8.0;

/// Returns the top and height of the vertical scroll bar's thumb in a track `track` tall, for a view scrolled
/// `scroll_top` rows down showing `visible` of `rows` rows. The last row can scroll to the top (EDITOR-029), so the
/// content is `rows + visible - 1` rows tall.
pub(crate) fn vertical_thumb(scroll_top: f32, rows: usize, visible: usize, track: f32) -> (f32, f32) {
    let content = to_float(rows.saturating_add(visible).saturating_sub(1).max(1));
    let thumb = ScrollThumb::new(scroll_top / to_float(rows.saturating_sub(1).max(1)), to_float(visible) / content, track, MINIMUM_THUMB);
    (thumb.start, thumb.length)
}

/// Returns the top and height of the part of a track `track` tall that the marks of the rows are in, each `mark` tall, beside the thumb of [`vertical_thumb`].
/// A row in the middle of the view has its mark at the middle of the thumb. The rest stands for the empty room that the last row can scroll over.
pub(crate) fn marked_part(rows: usize, visible: usize, track: f32, mark: f32) -> (f32, f32) {
    let (_, thumb) = vertical_thumb(0.0, rows, visible, track);
    let room = track - thumb;
    let half_view = room / to_float(rows.saturating_sub(1).max(1)) * to_float(visible) / 2.0;
    ((thumb / 2.0 - half_view).max(0.0), room + mark)
}

/// Returns the top of a mark `mark` tall for what is `offset` rows down, in the same scroll bar.
pub(crate) fn mark_top(offset: f32, rows: usize, visible: usize, track: f32, mark: f32) -> f32 {
    let (top, height) = marked_part(rows, visible, track, mark);
    top + offset / to_float(rows.saturating_sub(1).max(1)) * (height - mark)
}

/// Returns the left edge and width of the horizontal scroll bar's thumb in a track `track` wide, for a view scrolled `scroll_left` columns right showing
/// `visible` of `columns` columns. The thumb is never outside the track, however narrow that is, so in an editor without room for any it has no width.
pub(crate) fn horizontal_thumb(scroll_left: f32, columns: f32, visible: f32, track: f32) -> (f32, f32) {
    let columns = columns.max(1.0);
    let thumb = ScrollThumb::new(scroll_left / (columns - visible).max(1.0), visible / columns, track, MINIMUM_HORIZONTAL_THUMB);
    (thumb.start, thumb.length)
}

/// Returns the columns to scroll right so the thumb's left edge is at `thumb_left`, the inverse of [`horizontal_thumb`]: from none to where the last of
/// `columns` is the last one in view.
pub(crate) fn columns_for_thumb(thumb_left: f32, columns: f32, visible: f32, track: f32) -> f32 {
    let (start, length) = horizontal_thumb(0.0, columns, visible, track);
    ScrollThumb { start, length }.position_at(thumb_left, track) * (columns - visible).max(0.0)
}

/// Returns the top and height of the thumb in a track `track` tall beside a list whose first visible row is `first` and that shows `visible` of `rows` rows.
/// The thumb is at least `minimum` tall, but never taller than the track or outside it.
pub(crate) fn row_thumb(first: usize, rows: usize, visible: usize, track: f32, minimum: f32) -> (f32, f32) {
    let thumb = ScrollThumb::new(to_float(first) / to_float(rows.saturating_sub(visible).max(1)), to_float(visible) / to_float(rows.max(1)), track, minimum);
    (thumb.start, thumb.length)
}

/// Returns the rows to scroll down so the thumb's top is at `thumb_top`, the inverse of [`vertical_thumb`].
pub(crate) fn scroll_for_thumb(thumb_top: f32, rows: usize, visible: usize, track: f32) -> f32 {
    let (start, length) = vertical_thumb(0.0, rows, visible, track);
    ScrollThumb { start, length }.position_at(thumb_top, track) * to_float(rows.saturating_sub(1))
}

#[cfg(test)]
#[path = "../tests/unit/editor_geometry.rs"]
mod tests;
