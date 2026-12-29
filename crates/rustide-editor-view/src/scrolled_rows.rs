//! Which rows of an editor are in view, and how the view stays at its text while the hints and the row gap between the rows come and go (REFHINT-011,
//! PEEK-004).

use std::{borrow::Cow, ops::Range};

use rustide_editor::{DisplayMap, DisplayRow, EditorModel, RowArrangement, ZoomLevel, to_count, to_float};
use rustide_text::{ByteOffset, TextSnapshot};
use rustide_theme::ThemeMetrics;

use crate::{
    EditorView,
    editor_geometry::{EditorGeometry, RowSize, hint_height_in_rows},
};

/// The row at the top of the view.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) struct TopRow {
    /// The row.
    row: DisplayRow,
    /// How far its text begins below the top of the view, in heights of a row; less than nothing when it begins above.
    below_top: f32,
}

/// Which rows a view of a text shows: the pane of a split editor that has the focus or the other one, or the editor while it is one pane.
#[derive(Debug, Clone)]
pub(crate) struct ScrolledView<'model> {
    /// Which lines are shown as which rows.
    pub(crate) display: Cow<'model, DisplayMap>,
    /// How far the view is scrolled down, in heights of a row.
    pub(crate) scroll_top: f32,
    /// How high a hint is in the view, in heights of a row.
    pub(crate) hint_height: f32,
    /// How many rows a page moves in the view.
    pub(crate) page_rows: usize,
    /// How many whole rows fit in the view.
    pub(crate) whole_rows: usize,
}

impl ScrolledView<'_> {
    /// Returns the row at the top of the view. When the hint above a row is there, it is that row.
    pub(crate) fn row_at_top(&self) -> DisplayRow {
        self.row_at_offset(self.scroll_top)
    }

    /// Returns how many rows there are from the one at the top of the view to the last one that is whole in view. Without hints, that is a page.
    pub(crate) fn rows_below_top(&self) -> usize {
        if !self.has_hints_near() {
            return self.page_rows;
        }
        self.row_at_offset(self.scroll_top + to_float(self.page_rows)).get().saturating_sub(self.row_at_top().get()).max(1)
    }

    /// Returns the bytes of the lines in view and of those in the `more_rows` rows below: from the start of the first to the end of the last.
    pub(crate) fn lines(&self, snapshot: &TextSnapshot, more_rows: usize) -> Range<ByteOffset> {
        let last = self.display.row_count().saturating_sub(1);
        let first_row = self.row_at_top().get().min(last);
        let last_row = first_row.saturating_add(self.rows_below_top()).saturating_add(more_rows).min(last);
        let start = snapshot.line_start(self.display.line_of_row(DisplayRow::new(first_row))).unwrap_or_default();
        let end = snapshot.line_end(self.display.line_of_row(DisplayRow::new(last_row))).unwrap_or_else(|| snapshot.length());
        start..end.max(start)
    }

    /// Returns the row at `offset` heights of a row below the beginning of the text.
    fn row_at_offset(&self, offset: f32) -> DisplayRow {
        self.display.place_at(offset, self.hint_height).row
    }

    /// Returns whether there is a hint or a row gap less than a page above or below the top of the view. In a compared text and in one with rooms there can be
    /// room anywhere.
    fn has_hints_near(&self) -> bool {
        if self.display.compared_rows().is_some() || !self.display.rooms().is_empty() {
            return true;
        }
        let (top, page) = (self.row_at_top().get(), self.page_rows.saturating_add(1));
        let near = DisplayRow::new(top.saturating_sub(page))..DisplayRow::new(top.saturating_add(page));
        self.display.gap().is_some_and(|gap| near.contains(&gap.row)) || !self.display.hint_rows(near).is_empty()
    }
}

impl EditorView {
    /// Returns what the view shows that the editor's own fields are about, with `model`, which is the editor's.
    pub(crate) fn own_view<'model>(&self, model: &'model EditorModel) -> ScrolledView<'model> {
        let display = Cow::Borrowed(model.outlining().display_map());
        ScrolledView { display, scroll_top: self.scroll_top, hint_height: self.hint_height, page_rows: self.page_rows(), whole_rows: self.whole_rows() }
    }

    /// Returns what each view of the text shows, the one that the editor's own fields are about first: whatever is worked out for the lines in view is
    /// worked out for those of all of them (SPLIT-015). Nothing while the text is not open.
    pub(crate) fn scrolled_views(&self) -> impl Iterator<Item = ScrolledView<'_>> {
        self.model().map(|model| self.own_view(model)).into_iter().chain(self.other_view())
    }

    /// Returns how far down the text of `row` begins, in heights of a row, with the hints above it.
    pub(crate) fn offset_of_row(&self, row: DisplayRow) -> f32 {
        self.model().map_or_else(|| to_float(row.get()), |model| model.outlining().display_map().offset_of_row(row, self.hint_height))
    }

    /// Returns the row at the top of the view. When the hint above a row is there, it is that row.
    pub(crate) fn row_at_top(&self) -> DisplayRow {
        self.model().map_or_else(|| DisplayRow::new(to_count(self.scroll_top)), |model| self.own_view(model).row_at_top())
    }

    /// Returns the first row whose text is whole in view at the top.
    pub(crate) fn first_whole_row(&self) -> DisplayRow {
        let row = self.row_at_top();
        if self.offset_of_row(row) >= self.scroll_top { row } else { DisplayRow::new(row.get().saturating_add(1)) }
    }

    /// Returns how many rows there are from the one at the top of the view to the last one that is whole in view. Without hints, that is
    /// [`Self::page_rows`].
    pub(crate) fn rows_below_top(&self) -> usize {
        self.model().map_or_else(|| self.page_rows(), |model| self.own_view(model).rows_below_top())
    }

    /// Returns how many rows the caret moves by a page, so that it passes no row that was not in view. Without hints, that is [`Self::page_rows`].
    pub(crate) fn rows_of_caret_page(&self) -> usize {
        let rows = self.page_rows();
        if !self.model().is_some_and(|model| self.own_view(model).has_hints_near()) {
            return rows;
        }
        let display = self.model().map(|model| model.outlining().display_map());
        let is_beside = display.and_then(DisplayMap::compared_rows).is_some_and(|known| known.arrangement() != RowArrangement::Joined);
        if is_beside || display.is_some_and(|known| !known.rooms().is_empty()) {
            // The rows that only the other text has take their part of the page (COMPARE-033). With both in one editor the caret goes through all rows.
            return self.rows_below_top().max(1);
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

    /// Takes over how high a hint is at the zoom and the line spacing, which is a whole number of pixels, with `metrics` of the theme, and keeps the row at the
    /// top there.
    pub(crate) fn follow_hint_height(&mut self, metrics: &ThemeMetrics) {
        let size = self.model().map_or_else(|| RowSize::from(ZoomLevel::NORMAL), RowSize::of);
        self.hint_height = hint_height_in_rows(metrics, size);
        self.follow_rows();
    }

    /// Returns the top of `row` in pixels from that of the view, as `geometry` draws it.
    pub(crate) fn y_of_row(&self, geometry: &EditorGeometry, row: DisplayRow) -> f32 {
        self.model().map_or(0.0, |model| geometry.y_of_shown_row(model.outlining().display_map(), row, self.scroll_top))
    }
}
