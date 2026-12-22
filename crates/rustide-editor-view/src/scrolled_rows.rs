//! Which rows of an editor are in view, and how the view stays at its text while the hints and the row gap between the rows come and go (REFHINT-011,
//! PEEK-004).

use rustide_editor::{DisplayRow, EditorModel, ZoomLevel, to_count, to_float};
use rustide_theme::ThemeMetrics;

use crate::{
    EditorView,
    editor_geometry::{EditorGeometry, hint_height_in_rows},
};

/// The row at the top of the view.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct TopRow {
    /// The row.
    row: DisplayRow,
    /// How far its text begins below the top of the view, in heights of a row; less than nothing when it begins above.
    below_top: f32,
}

impl EditorView {
    /// Returns how far down the text of `row` begins, in heights of a row, with the hints above it.
    pub(crate) fn offset_of_row(&self, row: DisplayRow) -> f32 {
        self.model().map_or_else(|| to_float(row.get()), |model| model.outlining().display_map().offset_of_row(row, self.hint_height))
    }

    /// Returns the row at the top of the view. When the hint above a row is there, it is that row.
    pub(crate) fn row_at_top(&self) -> DisplayRow {
        self.row_at_offset(self.scroll_top)
    }

    /// Returns the first row whose text is whole in view at the top.
    pub(crate) fn first_whole_row(&self) -> DisplayRow {
        let row = self.row_at_top();
        if self.offset_of_row(row) >= self.scroll_top { row } else { DisplayRow::new(row.get().saturating_add(1)) }
    }

    /// Returns how many rows there are from the one at the top of the view to the last one that is whole in view. Without hints, that is
    /// [`Self::page_rows`].
    pub(crate) fn rows_below_top(&self) -> usize {
        let rows = self.page_rows();
        if !self.has_hints_near() {
            return rows;
        }
        self.row_at_offset(self.scroll_top + to_float(rows)).get().saturating_sub(self.row_at_top().get()).max(1)
    }

    /// Returns how many rows the caret moves by a page, so that it passes no row that was not in view. Without hints, that is [`Self::page_rows`].
    pub(crate) fn rows_of_caret_page(&self) -> usize {
        let rows = self.page_rows();
        if !self.has_hints_near() {
            return rows;
        }
        let top = self.row_at_top().get();
        let hints_in = |first: usize, end: usize| {
            self.model().map_or(0, |model| model.outlining().display_map().hint_rows(DisplayRow::new(first)..DisplayRow::new(end)).len())
        };
        let hints = hints_in(top, top.saturating_add(rows).saturating_add(1)).max(hints_in(top.saturating_sub(rows), top.saturating_add(1)));
        // A row gap that takes most of the view leaves few rows to move by; half a page is the least, so that the caret gets past the gap.
        let gap_rows = self.model().and_then(|model| model.outlining().display_map().gap()).map_or(0, |gap| gap.rows.min(rows / 2));
        rows.saturating_sub(to_count((to_float(hints) * self.hint_height).ceil())).saturating_sub(gap_rows).max(1)
    }

    /// Returns how many rows high everything is that can be scrolled, as the scroll bar shows it: the rows with the hints between them.
    pub(crate) fn scrolled_height(&self) -> usize {
        to_count(self.last_scroll_top().ceil()).saturating_add(1)
    }

    /// Returns how far down the view scrolls at most, in heights of a row: until the last row is at its top (EDITOR-029), or the end of a gap that stands
    /// below the last row (PEEK-004).
    pub(crate) fn last_scroll_top(&self) -> f32 {
        self.offset_of_row(DisplayRow::new(self.last_row().get().saturating_add(1))) - 1.0
    }

    /// Returns the last row of the text.
    pub(crate) fn last_row(&self) -> DisplayRow {
        DisplayRow::new(self.model().map_or(0, |model| model.outlining().display_map().row_count().saturating_sub(1)))
    }

    /// Keeps which row is at the top of the view after it was scrolled.
    pub(crate) fn note_top_row(&mut self) {
        let row = self.row_at_top();
        self.top_row = TopRow { row, below_top: self.offset_of_row(row) - self.scroll_top };
    }

    /// Scrolls so that the row at the top of the view is where it was before hints above it came or went (REFHINT-011). Without hints nothing changes.
    /// At the very top the view stays there, so that a hint above the first line is seen.
    pub(crate) fn follow_rows(&mut self) {
        if self.scroll_top > 0.0 {
            self.scroll_top = (self.offset_of_row(self.top_row.row) - self.top_row.below_top).max(0.0);
        } else {
            self.note_top_row();
        }
    }

    /// Takes over how high a hint is at the zoom, which is a whole number of pixels, with `metrics` of the theme, and keeps the row at the top there.
    pub(crate) fn follow_hint_height(&mut self, metrics: &ThemeMetrics) {
        let zoom = self.model().map_or(ZoomLevel::NORMAL, EditorModel::zoom);
        self.hint_height = hint_height_in_rows(metrics, zoom);
        self.follow_rows();
    }

    /// Returns the top of `row` in pixels from that of the view, as `geometry` draws it.
    pub(crate) fn y_of_row(&self, geometry: &EditorGeometry, row: DisplayRow) -> f32 {
        self.model().map_or(0.0, |model| geometry.y_of_shown_row(model.outlining().display_map(), row, self.scroll_top))
    }

    /// Returns the row at `offset` heights of a row below the beginning of the text.
    fn row_at_offset(&self, offset: f32) -> DisplayRow {
        self.model().map_or_else(|| DisplayRow::new(to_count(offset)), |model| model.outlining().display_map().place_at(offset, self.hint_height).row)
    }

    /// Returns whether there is a hint or a row gap less than a page above or below the top of the view.
    fn has_hints_near(&self) -> bool {
        let (top, page) = (self.row_at_top().get(), self.page_rows().saturating_add(1));
        let near = DisplayRow::new(top.saturating_sub(page))..DisplayRow::new(top.saturating_add(page));
        self.model().is_some_and(|model| {
            let display = model.outlining().display_map();
            display.gap().is_some_and(|gap| near.contains(&gap.row)) || !display.hint_rows(near).is_empty()
        })
    }
}
