//! The [`SurfaceMarks`] type.

use std::{mem, ops::Range};

use rustide_editor::TextMarks;
use rustide_text::{ByteOffset, LineIndex};
use rustide_theme::{ThemeColor, ThemeColors};

use crate::{MarkTrack, MarkedText, ShownLine, TextMarkKind, scroll_bar_marks::ScrollBarMarks};

/// What features have put on the text of a [`crate::TextSurface`]: the marks (QUICKFIND-014), where those of the scroll bar are, and the area that a search is
/// limited to (QUICKFIND-038). The surface keeps one of these, hands on what features set, and asks for the columns to draw in the lines in view.
#[derive(Debug, Default)]
pub struct SurfaceMarks {
    /// The marks of each kind that has some, in the order in which they are drawn.
    kinds: Vec<(&'static TextMarkKind, TextMarks)>,
    /// Where the marks in the scroll bar are; `None` after the marks have changed.
    scroll_bar: Option<ScrollBarMarks>,
    /// Where they are in the scroll bar of the other view of the text, while two views take turns ([`Self::exchange_scroll_bars`]).
    other_scroll_bar: Option<ScrollBarMarks>,
    /// The part of the text that a search is limited to, if one is.
    area: Option<TextMarks>,
}

/// Marks of one color.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ColoredMarks<Place> {
    /// The color.
    pub color: ThemeColor,
    /// The color of the border inside their edges, if they have one.
    pub border: Option<ThemeColor>,
    /// Where they are.
    pub places: Vec<Place>,
}

/// The columns that the searched area covers in a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AreaColumns {
    /// The columns in view.
    pub columns: Range<usize>,
    /// Whether the area goes on to the left of the view, where its left border is out of view too.
    pub is_cut_at_left: bool,
}

impl SurfaceMarks {
    /// Shows `marks` as those of `kind`, in place of the ones before, or takes these away.
    pub fn set(&mut self, kind: &'static TextMarkKind, marks: Option<TextMarks>) {
        self.kinds.retain(|(known, _)| known.id != kind.id);
        if let Some(added) = marks {
            let place = self.kinds.partition_point(|(known, _)| known.order <= kind.order);
            self.kinds.insert(place, (kind, added));
        }
        self.scroll_bar = None;
        self.other_scroll_bar = None;
    }

    /// Makes `area` the part of the text that a search is limited to, or none.
    pub fn set_area(&mut self, area: Option<TextMarks>) {
        self.area = area;
    }

    /// Returns whether a kind that is drawn over those with `order` has a mark exactly at `range` of `text`.
    pub fn has_mark_over(&self, text: &impl MarkedText, range: &Range<ByteOffset>, order: u32) -> bool {
        let over = self.kinds.iter().filter(|(kind, marks)| kind.order > order && text.knows(marks));
        over.into_iter().any(|(_, marks)| marks.touching(range.clone(), text.map_from(marks)).contains(range))
    }

    /// Returns what that part covers in each of `lines` of `text`, which are in view, with what tells the line.
    pub fn searched_area<Row: Copy>(&self, text: &impl MarkedText, lines: impl IntoIterator<Item = (Row, ShownLine)>) -> Vec<(Row, AreaColumns)> {
        let Some(area) = self.area.as_ref().filter(|marks| text.knows(marks)) else { return Vec::new() };
        let map = text.map_from(area);
        let mut covered = Vec::new();
        for (row, line) in lines {
            covered.extend(area.touching(line.range().clone(), &map).into_iter().filter(|part| !part.is_empty()).filter_map(|part| {
                let columns = line.columns_of(&part)?;
                Some((row, AreaColumns { columns, is_cut_at_left: line.is_cut_at_left(&part) }))
            }));
        }
        covered
    }

    /// Returns the columns that the marks cover in each of `lines` of `text`, which are in view, with what tells the line, in the order in which they are
    /// drawn. An empty mark covers none and is drawn as a thin line.
    pub fn behind_text<Row: Copy>(
        &self,
        text: &impl MarkedText,
        lines: impl IntoIterator<Item = (Row, ShownLine)>,
        colors: &ThemeColors,
    ) -> Vec<ColoredMarks<(Row, Range<usize>)>> {
        let known: Vec<_> = self.kinds.iter().filter(|(_, marks)| text.knows(marks)).map(|(kind, marks)| (kind, marks, text.map_from(marks))).collect();
        let mut drawn: Vec<ColoredMarks<(Row, Range<usize>)>> = known
            .iter()
            .map(|(kind, ..)| ColoredMarks { color: (kind.fill)(colors), border: kind.border.map(|border| border(colors)), places: Vec::new() })
            .collect();
        if known.is_empty() {
            return drawn;
        }
        for (row, line) in lines {
            for ((_, marks, map), colored) in known.iter().zip(&mut drawn) {
                let touching = marks.touching(line.range().clone(), map);
                colored.places.extend(touching.into_iter().filter_map(|mark| Some((row, line.columns_of(&mark)?))));
            }
        }
        drawn
    }

    /// Returns the columns whose text has the color of a mark instead of its own ([`TextMarkKind::text`]) in each of `lines` of `text`, which are in view,
    /// with what tells the line, in the order in which the kinds are drawn. While no kind with marks has such a color, `lines` are not looked at.
    pub fn text_colors<Row: Copy>(
        &self,
        text: &impl MarkedText,
        lines: impl IntoIterator<Item = (Row, ShownLine)>,
        colors: &ThemeColors,
    ) -> Vec<(Row, Range<usize>, ThemeColor)> {
        let coloring: Vec<_> = self.known_kinds(text).filter_map(|(kind, marks)| Some((kind.text?(colors), marks, text.map_from(marks)))).collect();
        if coloring.is_empty() {
            return Vec::new();
        }
        let mut colored = Vec::new();
        for (row, line) in lines {
            for (color, marks, map) in &coloring {
                let covered = marks.touching(line.range().clone(), map).into_iter().filter_map(|mark| line.columns_of(&mark));
                colored.extend(covered.filter(|columns| !columns.is_empty()).map(|columns| (row, columns, *color)));
            }
        }
        colored
    }

    /// Returns the icon of the margin ([`TextMarkKind::margin_icon`]) for each of `lines` of `text` in which a mark of a kind with one begins, with what
    /// tells the line, in the order in which the kinds are drawn. While no kind with marks has an icon, `lines` are not looked at.
    pub fn margin_icons<Row: Copy>(&self, text: &impl MarkedText, lines: impl IntoIterator<Item = (Row, LineIndex)>) -> Vec<(Row, &'static str)> {
        let with_icon: Vec<_> = self.known_kinds(text).filter_map(|(kind, marks)| Some((kind.margin_icon?, marks, text.map_from(marks)))).collect();
        if with_icon.is_empty() {
            return Vec::new();
        }
        let snapshot = text.snapshot();
        let mut icons = Vec::new();
        for (row, line) in lines {
            let (Some(start), Some(end)) = (snapshot.line_start(line), snapshot.line_end(line)) else { continue };
            let begun = with_icon.iter().filter(|(_, marks, map)| marks.touching(start..end, map).iter().any(|mark| mark.start >= start));
            icons.extend(begun.map(|(icon, ..)| (row, *icon)));
        }
        icons
    }

    /// Brings the places of the marks in the scroll bar up to date, which are in `track`.
    pub fn follow_scroll_bar(&mut self, text: &impl MarkedText, track: MarkTrack) {
        let is_current = self.scroll_bar.as_mut().is_some_and(|made| made.follow(&self.kinds, text, track));
        if !is_current {
            self.scroll_bar = Some(ScrollBarMarks::new(&self.kinds, text, track));
        }
    }

    /// Goes on with the scroll bar of the other of two views of the text, such as the panes of a split editor, whose scroll bars differ in height or in the
    /// rows they stand for. The places in each stay as they were worked out, so that drawing one view after the other works out neither anew.
    pub const fn exchange_scroll_bars(&mut self) {
        mem::swap(&mut self.scroll_bar, &mut self.other_scroll_bar);
    }

    /// Returns the marks in the scroll bar, from their top to their bottom, as they were worked out last, in the order in which they are drawn.
    pub fn in_scroll_bar(&self, colors: &ThemeColors) -> Vec<ColoredMarks<Range<f32>>> {
        let kinds = self.scroll_bar.iter().flat_map(ScrollBarMarks::places);
        kinds.filter_map(|(kind, places)| Some(ColoredMarks { color: kind.scroll_bar?(colors), border: None, places })).collect()
    }

    /// Returns the kinds that have marks which `text` knows, in the order in which they are drawn, each with its marks.
    fn known_kinds<'marks>(&'marks self, text: &impl MarkedText) -> impl Iterator<Item = (&'static TextMarkKind, &'marks TextMarks)> {
        self.kinds.iter().filter(|(_, marks)| text.knows(marks)).map(|(kind, marks)| (*kind, marks))
    }
}

#[cfg(test)]
#[path = "../tests/unit/surface_marks.rs"]
mod tests;
