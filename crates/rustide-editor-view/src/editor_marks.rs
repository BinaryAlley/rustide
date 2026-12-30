//! The [`EditorMarks`] and [`FrameLineBar`] types.

use std::ops::Range;

use gpui::SharedString;
use rustide_editor::{EditorModel, TextMarks};
use rustide_text::{ByteOffset, LineIndex};
use rustide_theme::{ThemeColor, ThemeColors};
use rustide_user_interface::{AreaColumns, ColoredMarks, LineTooltip, MarkNote, MarkTrack, MarkWords, ShownLine, SurfaceMarks, TextMarkKind};

use crate::{
    bracket_marks::BracketMarks,
    editor_frame::{EditorFrame, FrameRectangle, FrameRow, Viewport},
    editor_geometry::{EditorGeometry, to_count, to_float},
    selected_text::SelectedText,
    symbol_highlights::SymbolHighlights,
};

/// The marks on the text, those of features and the editor's own, and the area that a search is limited to, as the editor draws them.
#[derive(Debug, Default)]
pub(crate) struct EditorMarks {
    /// The marks to draw.
    marks: SurfaceMarks,
    /// The marked symbol at the caret.
    pub(crate) symbol: SymbolHighlights,
    /// The marked places of the selected text.
    pub(crate) selected_text: SelectedText,
    /// The marked brackets at the carets.
    pub(crate) brackets: BracketMarks,
}

/// The bar of a row in the margin left of the line numbers (COVERAGE-020).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct FrameLineBar {
    /// The number of the row's line.
    pub(crate) number: usize,
    /// The row's top.
    pub(crate) top: f32,
    /// The color.
    pub(crate) color: ThemeColor,
    /// Says what the bar means.
    pub(crate) tooltip: Option<LineTooltip>,
}

impl EditorMarks {
    /// Shows `marks` as those of `kind`, in place of the ones before, or takes these away.
    pub(crate) fn set(&mut self, kind: &'static TextMarkKind, marks: Option<TextMarks>) {
        self.marks.set(kind, marks);
    }

    /// Shows `words` with the marks of `kind`, in place of the ones before, or takes these away.
    pub(crate) fn set_words(&mut self, kind: &'static TextMarkKind, words: Option<MarkWords>) {
        self.marks.set_words(kind, words);
    }

    /// Puts `note` behind the line of the marks of `kind`, in place of the one before, or takes this away.
    pub(crate) fn set_note(&mut self, kind: &'static TextMarkKind, note: Option<MarkNote>) {
        self.marks.set_note(kind, note);
    }

    /// Returns whether a kind that is drawn over those with `order` has a mark exactly at `range` of the text of `model`.
    pub(crate) fn has_mark_over(&self, model: &EditorModel, range: &Range<ByteOffset>, order: u32) -> bool {
        self.marks.has_mark_over(model, range, order)
    }

    /// Makes `area` the part of the text that a search is limited to, or none.
    pub(crate) fn set_area(&mut self, area: Option<TextMarks>) {
        self.marks.set_area(area);
    }

    /// Returns the rectangle of each line of that part in `frame`, which shows `model` in `viewport`. A line that goes on to the left of the view has its left
    /// edge, where a border is, out of view too.
    pub(crate) fn searched_area(&self, model: &EditorModel, frame: &EditorFrame, (geometry, viewport): (&EditorGeometry, Viewport)) -> Vec<FrameRectangle> {
        let covered = self.marks.searched_area(model, shown_lines(model, frame, (geometry, viewport)));
        let rectangles = covered.into_iter().map(|(row, AreaColumns { columns, is_cut_at_left })| {
            let rectangle = rectangle_of(&columns, row, (geometry, viewport));
            let beyond = if is_cut_at_left { geometry.character_width } else { 0.0 };
            FrameRectangle { left: rectangle.left - beyond, width: rectangle.width + beyond, ..rectangle }
        });
        rectangles.collect()
    }

    /// Returns the marks behind the text of `frame`, which shows `model` in `viewport`, in the order in which they are drawn. An empty mark is `line_width`
    /// wide.
    pub(crate) fn behind_text(
        &self,
        model: &EditorModel,
        frame: &EditorFrame,
        (geometry, viewport): (&EditorGeometry, Viewport),
        line_width: f32,
        colors: &ThemeColors,
    ) -> Vec<ColoredMarks<FrameRectangle>> {
        let covered = self.marks.behind_text(model, shown_lines(model, frame, (geometry, viewport)), colors);
        let in_pixels = |(row, columns): (&FrameRow, Range<usize>)| {
            let rectangle = rectangle_of(&columns, row, (geometry, viewport));
            if columns.is_empty() { FrameRectangle { width: line_width, ..rectangle } } else { rectangle }
        };
        covered
            .into_iter()
            .map(|ColoredMarks { color, border, places }| ColoredMarks { color, border, places: places.into_iter().map(in_pixels).collect() })
            .collect()
    }

    /// Returns the columns whose text is drawn in the color of a mark instead of its own, each with the number of its line, in the order in which they are
    /// drawn (DEBUGRUN-040). `frame` shows `model` in `viewport`.
    pub(crate) fn text_colors(
        &self,
        model: &EditorModel,
        frame: &EditorFrame,
        (geometry, viewport): (&EditorGeometry, Viewport),
        colors: &ThemeColors,
    ) -> Vec<(usize, Range<usize>, ThemeColor)> {
        let colored = self.marks.text_colors(model, shown_lines(model, frame, (geometry, viewport)), colors);
        colored.into_iter().map(|(row, columns, color)| (row.number, columns, color)).collect()
    }

    /// Returns the icons of the marks in the margin, each with the number and the top of the row beside which it stands, in the order in which they are
    /// drawn (DEBUGRUN-040). A row that stands for folded lines has those of all of them, each icon once (COMPARE-055). `frame` shows `model`.
    pub(crate) fn margin_icons(&self, model: &EditorModel, frame: &EditorFrame) -> Vec<(usize, f32, &'static str)> {
        let lines_of =
            |row: &FrameRow| LineIndex::new(row.number.saturating_sub(1))..LineIndex::new(row.number.saturating_sub(1).saturating_add(row.line_count));
        self.marks
            .margin_icons_of_runs(model, frame.rows.iter().map(|row| (row, lines_of(row))))
            .into_iter()
            .map(|(row, icon)| (row.number, row.top, icon))
            .collect()
    }

    /// Returns the bars beside the rows of `frame`, which shows `model` (COVERAGE-020). A row that stands for folded lines has one for all of them.
    pub(crate) fn line_bars(&self, model: &EditorModel, frame: &EditorFrame, colors: &ThemeColors) -> Vec<FrameLineBar> {
        let runs = frame.rows.iter().map(|row| {
            let first = row.number.saturating_sub(1);
            (row, LineIndex::new(first)..LineIndex::new(first.saturating_add(row.line_count)))
        });
        let bars = self.marks.line_bars(model, runs, colors);
        bars.into_iter().map(|(row, color, tooltip)| FrameLineBar { number: row.number, top: row.top, color, tooltip }).collect()
    }

    /// Returns the marks of the lines with a bar in their column of the scroll bar, as [`Self::in_scroll_bar`] returns the others (COVERAGE-021).
    pub(crate) fn line_bars_in_scroll_bar(&self, colors: &ThemeColors) -> Vec<ColoredMarks<Range<f32>>> {
        self.marks.line_bars_in_scroll_bar(colors)
    }

    /// Returns the tooltip of the margin icon `icon`, if a feature gave one (DEBUGRUN-047).
    pub(crate) fn icon_tooltip(&self, icon: &str) -> Option<SharedString> {
        self.marks.icon_tooltip(icon)
    }

    /// Returns the words that stand behind lines of `frame`, which shows `model`, each with the row of its line (DEBUGRUN-042). A row that stands for a
    /// collapsed region has none.
    pub(crate) fn words_after_lines<'frame>(&self, model: &EditorModel, frame: &'frame EditorFrame) -> Vec<(&'frame FrameRow, SharedString)> {
        self.marks.words_after_lines(model, whole_lines(frame))
    }

    /// Returns the notes that stand behind lines of `frame`, which shows `model`, each with the row of its line (DEBUGRUN-060). A row that stands for a
    /// collapsed region has none.
    pub(crate) fn notes_after_lines<'frame>(&self, model: &EditorModel, frame: &'frame EditorFrame) -> Vec<(&'frame FrameRow, &MarkNote)> {
        self.marks.notes_after_lines(model, whole_lines(frame))
    }

    /// Returns the note of the text of `model`, and where its mark ends, in view or not (DEBUGRUN-061).
    pub(crate) fn placed_note(&self, model: &EditorModel) -> Option<(&MarkNote, ByteOffset)> {
        self.marks.placed_note(model)
    }

    /// Brings the places of the marks in the scroll bar up to date, which are in `track`.
    pub(crate) fn follow_scroll_bar(&mut self, model: &EditorModel, track: MarkTrack) {
        self.marks.follow_scroll_bar(model, track);
    }

    /// Goes on with the scroll bar of the other pane of a split editor, whose places stay as they were worked out last.
    pub(crate) const fn exchange_scroll_bars(&mut self) {
        self.marks.exchange_scroll_bars();
    }

    /// Returns the marks in the scroll bar, from their top to their bottom, as they were worked out last, in the order in which they are drawn.
    pub(crate) fn in_scroll_bar(&self, colors: &ThemeColors) -> Vec<ColoredMarks<Range<f32>>> {
        self.marks.in_scroll_bar(colors)
    }
}

/// Returns the rows of `frame` that show a line and stand for no collapsed region, each with its line.
fn whole_lines(frame: &EditorFrame) -> impl Iterator<Item = (&FrameRow, LineIndex)> {
    frame.rows.iter().filter(|row| row.collapsed_box.is_none()).map(|row| (row, LineIndex::new(row.number.saturating_sub(1))))
}

/// Returns the rows of `frame` with what `viewport` shows of their lines of `model`. The name of a collapsed region stands in place of its line, whose marks
/// would be behind other letters, so such a row is left out.
fn shown_lines<'frame>(
    model: &EditorModel,
    frame: &'frame EditorFrame,
    (geometry, viewport): (&EditorGeometry, Viewport),
) -> impl Iterator<Item = (&'frame FrameRow, ShownLine)> {
    let first_column = to_count(viewport.scroll_left.floor());
    let columns = first_column..first_column.saturating_add(geometry.columns_in(viewport.width)).saturating_add(2);
    let rows = frame.rows.iter().filter(|row| row.collapsed_box.is_none() || !row.text.is_empty());
    rows.filter_map(move |row| Some((row, ShownLine::new(model, LineIndex::new(row.number.saturating_sub(1)), columns.clone())?)))
}

/// Returns where `columns` of `row` are.
fn rectangle_of(columns: &Range<usize>, row: &FrameRow, (geometry, viewport): (&EditorGeometry, Viewport)) -> FrameRectangle {
    FrameRectangle {
        left: geometry.x_of_column(to_float(columns.start), viewport.scroll_left),
        top: row.top,
        width: to_float(columns.len()) * geometry.character_width,
        height: geometry.line_height,
    }
}

#[cfg(test)]
#[path = "../tests/unit/editor_marks.rs"]
mod tests;
