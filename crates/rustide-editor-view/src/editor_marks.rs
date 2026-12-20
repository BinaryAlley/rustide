//! The [`EditorMarks`] type.

use std::ops::Range;

use rustide_editor::{EditorModel, ShownCharacter, TextMarks, shown_characters};
use rustide_text::{Bias, ByteOffset, LineIndex};
use rustide_theme::{ThemeColor, ThemeColors};
use rustide_user_interface::TextMarkKind;

use crate::{
    editor_frame::{EditorFrame, FrameRectangle, FrameRow, Viewport},
    editor_geometry::{EditorGeometry, to_count, to_float},
    scroll_bar_marks::ScrollBarMarks,
};

/// The marks that features have put on the text (QUICKFIND-014), where those of the scroll bar are, and the area that a search is limited to (QUICKFIND-038).
#[derive(Debug, Default)]
pub(crate) struct EditorMarks {
    /// The marks of each kind that has some, in the order in which they are drawn.
    kinds: Vec<(&'static TextMarkKind, TextMarks)>,
    /// Where the marks in the scroll bar are; `None` after the marks have changed.
    scroll_bar: Option<ScrollBarMarks>,
    /// The part of the text that a search is limited to, if one is.
    area: Option<TextMarks>,
}

/// Marks of one color.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ColoredMarks<Place> {
    /// The color.
    pub(crate) color: ThemeColor,
    /// Where they are.
    pub(crate) places: Vec<Place>,
}

impl EditorMarks {
    /// Shows `marks` as those of `kind`, in place of the ones before, or takes these away.
    pub(crate) fn set(&mut self, kind: &'static TextMarkKind, marks: Option<TextMarks>) {
        self.kinds.retain(|(known, _)| known.id != kind.id);
        if let Some(added) = marks {
            let place = self.kinds.partition_point(|(known, _)| known.order <= kind.order);
            self.kinds.insert(place, (kind, added));
        }
        self.scroll_bar = None;
    }

    /// Makes `area` the part of the text that a search is limited to, or none.
    pub(crate) fn set_area(&mut self, area: Option<TextMarks>) {
        self.area = area;
    }

    /// Returns the rectangle of each line of that part in `frame`, which shows `model` in `viewport`. A line that goes on to the left of the view has its left
    /// edge, where a border is, out of view too.
    pub(crate) fn searched_area(&self, model: &EditorModel, frame: &EditorFrame, (geometry, viewport): (&EditorGeometry, Viewport)) -> Vec<FrameRectangle> {
        let Some(area) = self.area.as_ref().filter(|marks| is_known(marks, model)) else { return Vec::new() };
        let map = map_to(model, area);
        let mut rectangles = Vec::new();
        for (row, shown) in shown_lines(model, frame, (geometry, viewport)) {
            rectangles.extend(area.touching(shown.range.clone(), &map).into_iter().filter(|part| !part.is_empty()).filter_map(|part| {
                let covered = shown.rectangle_of(&part, row.top, (geometry, viewport))?;
                let is_cut = shown.range.start.get() > shown.line_start && part.start < shown.range.start;
                let beyond = if is_cut { geometry.character_width } else { 0.0 };
                Some(FrameRectangle { left: covered.left - beyond, width: covered.width + beyond, ..covered })
            }));
        }
        rectangles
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
        let known: Vec<_> = self.kinds.iter().filter(|(_, marks)| is_known(marks, model)).map(|(kind, marks)| (kind, marks, map_to(model, marks))).collect();
        let mut drawn: Vec<ColoredMarks<FrameRectangle>> =
            known.iter().map(|(kind, ..)| ColoredMarks { color: (kind.fill)(colors), places: Vec::new() }).collect();
        if known.is_empty() {
            return drawn;
        }
        for (row, shown) in shown_lines(model, frame, (geometry, viewport)) {
            for ((_, marks, map), colored) in known.iter().zip(&mut drawn) {
                colored.places.extend(marks.touching(shown.range.clone(), map).into_iter().filter_map(|mark| {
                    let covered = shown.rectangle_of(&mark, row.top, (geometry, viewport))?;
                    Some(if covered.width > 0.0 { covered } else { FrameRectangle { width: line_width, ..covered } })
                }));
            }
        }
        drawn
    }

    /// Brings the places of the marks in the scroll bar up to date, which is `height` high. A mark is `mark_height` high.
    pub(crate) fn follow_scroll_bar(&mut self, model: &EditorModel, height: f32, mark_height: f32) {
        let is_current = self.scroll_bar.as_mut().is_some_and(|made| made.follow(&self.kinds, model, height, mark_height));
        if !is_current {
            self.scroll_bar = Some(ScrollBarMarks::new(&self.kinds, model, height, mark_height));
        }
    }

    /// Returns the marks in the scroll bar, from their top to their bottom, as they were worked out last, in the order in which they are drawn.
    pub(crate) fn in_scroll_bar(&self, colors: &ThemeColors) -> Vec<ColoredMarks<Range<f32>>> {
        let kinds = self.scroll_bar.iter().flat_map(ScrollBarMarks::places);
        kinds.filter_map(|(kind, places)| Some(ColoredMarks { color: kind.scroll_bar?(colors), places })).collect()
    }
}

/// Returns the rows of `frame` with what `viewport` shows of their lines of `model`. The name of a collapsed region stands in place of its line, whose marks
/// would be behind other letters, so such a row is left out.
fn shown_lines<'frame>(
    model: &EditorModel,
    frame: &'frame EditorFrame,
    (geometry, viewport): (&EditorGeometry, Viewport),
) -> impl Iterator<Item = (&'frame FrameRow, ShownLine)> {
    let rows = frame.rows.iter().filter(|row| row.collapsed_box.is_none() || !row.text.is_empty());
    rows.filter_map(move |row| Some((row, ShownLine::new(model, LineIndex::new(row.number.saturating_sub(1)), geometry, viewport)?)))
}

/// Returns whether `model` knows the version of `marks`.
pub(crate) fn is_known(marks: &TextMarks, model: &EditorModel) -> bool {
    marks.version() <= model.version()
}

/// Returns what says where an offset of `marks` is in the text of `model` now. Only between the first and the last place that was edited since does it go
/// through the edits: what is before them has not moved, and what is behind them has moved as a whole. So typing on, which edits one place, costs the same
/// after many letters as after one.
pub(crate) fn map_to(model: &EditorModel, marks: &TextMarks) -> impl Fn(ByteOffset, Bias) -> ByteOffset {
    let version = marks.version();
    let change = model.changed_since(version).ok().flatten();
    move |offset, bias| match change {
        None => offset,
        Some(edited) if offset < edited.start => offset,
        Some(edited) if offset > edited.old_end => ByteOffset::new(offset.get().saturating_sub(edited.old_end.get()).saturating_add(edited.new_end.get())),
        Some(_) => model.map_offset(offset, version, bias).unwrap_or(offset),
    }
}

/// The part of a line that is in view.
#[derive(Debug)]
struct ShownLine {
    /// Where the line starts.
    line_start: usize,
    /// Where the line ends, without its line break.
    line_end: usize,
    /// The characters in view.
    characters: Vec<ShownCharacter>,
    /// Where they are in the text.
    range: Range<ByteOffset>,
    /// The column behind the last of them.
    end_column: usize,
}

impl ShownLine {
    /// Returns what `viewport` shows of `line` of `model`, or `None` when the line ends before it.
    fn new(model: &EditorModel, line: LineIndex, geometry: &EditorGeometry, viewport: Viewport) -> Option<Self> {
        let snapshot = model.snapshot();
        let text = snapshot.line_text(line)?;
        let line_start = snapshot.line_start(line)?.get();
        let first_column = to_count(viewport.scroll_left.floor());
        let columns = first_column..first_column.saturating_add(geometry.columns_in(viewport.width)).saturating_add(2);
        let characters: Vec<ShownCharacter> = shown_characters(&text, columns, model.settings().tab_size).collect();
        let (start, end, end_column) = match (characters.first(), characters.last()) {
            (Some(first), Some(last)) => {
                let length = text.get(last.offset..).and_then(|rest| rest.chars().next()).map_or(0, char::len_utf8);
                (first.offset, last.offset.saturating_add(length), last.column.saturating_add(last.count))
            }
            _ if text.is_empty() => (0, 0, 0),
            _ => return None,
        };
        let at = |offset: usize| ByteOffset::new(line_start.saturating_add(offset));
        Some(Self { line_start, line_end: line_start.saturating_add(text.len()), range: at(start)..at(end), characters, end_column })
    }

    /// Returns what `mark` covers of the line, which is drawn at `top`, or `None` when that is nothing. An empty mark has no width.
    fn rectangle_of(&self, mark: &Range<ByteOffset>, top: f32, (geometry, viewport): (&EditorGeometry, Viewport)) -> Option<FrameRectangle> {
        let (start, width) = self.columns_of(mark)?;
        Some(FrameRectangle {
            left: geometry.x_of_column(to_float(start), viewport.scroll_left),
            top,
            width: to_float(width) * geometry.character_width,
            height: geometry.line_height,
        })
    }

    /// Returns the first column in view that `mark` covers and how many, none for an empty one, or `None` when it covers nothing here. One that goes on in the
    /// next line covers a column behind the text, as a selection does.
    fn columns_of(&self, mark: &Range<ByteOffset>) -> Option<(usize, usize)> {
        let start = self.column_of(mark.start);
        if mark.is_empty() {
            return Some((start, 0));
        }
        let goes_on = mark.end.get() > self.line_end && self.range.end.get() == self.line_end;
        let end = self.column_of(mark.end).saturating_add(usize::from(goes_on));
        (end > start).then(|| (start, end.saturating_sub(start)))
    }

    /// Returns the column of `offset`, kept in view.
    fn column_of(&self, offset: ByteOffset) -> usize {
        let in_line = offset.get().saturating_sub(self.line_start);
        let index = self.characters.partition_point(|character| character.offset < in_line);
        self.characters.get(index).map_or(self.end_column, |character| character.column)
    }
}

#[cfg(test)]
#[path = "../tests/unit/editor_marks.rs"]
mod tests;
