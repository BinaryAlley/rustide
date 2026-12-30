//! The [`SurfaceMarks`] type.

use std::{mem, ops::Range};

use gpui::SharedString;
use rustide_editor::TextMarks;
use rustide_text::{ByteOffset, LineIndex};
use rustide_theme::{ThemeColor, ThemeColors};

use crate::{LineTooltip, MarkBorder, MarkNote, MarkTrack, MarkWords, MarkedText, ShownLine, TextMarkKind, scroll_bar_marks::ScrollBarMarks};

/// What features have put on the text of a [`crate::TextSurface`]: the marks (QUICKFIND-014), where those of the scroll bar are, and the area that a search is
/// limited to (QUICKFIND-038). The surface keeps one of these, hands on what features set, and asks for the columns to draw in the lines in view.
#[derive(Debug, Default)]
pub struct SurfaceMarks {
    /// The marks of each kind that has some, in the order in which they are drawn.
    kinds: Vec<(&'static TextMarkKind, TextMarks)>,
    /// The words of the kinds that have some, by the kind's name. Each of these kinds has marks.
    words: Vec<(&'static str, MarkWords)>,
    /// The notes of the kinds that have one, by the kind's name. Each of these kinds has marks.
    notes: Vec<(&'static str, MarkNote)>,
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
    /// The border inside their edges, if they have one.
    pub border: Option<MarkBorder<ThemeColor>>,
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
        } else {
            self.set_words(kind, None);
            self.set_note(kind, None);
        }
        self.scroll_bar = None;
        self.other_scroll_bar = None;
    }

    /// Gives the marks that `kind` has now, and those that take their place, the words `words`, in place of the ones before, or takes these away. A kind
    /// without marks gets none.
    pub fn set_words(&mut self, kind: &'static TextMarkKind, words: Option<MarkWords>) {
        self.words.retain(|(known, _)| *known != kind.id);
        if let Some(added) = words.filter(|_| self.has_marks(kind)) {
            self.words.push((kind.id, added));
        }
    }

    /// Gives the marks that `kind` has now, and those that take their place, the note `note`, in place of the one before, or takes this away. A kind without
    /// marks gets none.
    pub fn set_note(&mut self, kind: &'static TextMarkKind, note: Option<MarkNote>) {
        self.notes.retain(|(known, _)| *known != kind.id);
        if let Some(added) = note.filter(|_| self.has_marks(kind)) {
            self.notes.push((kind.id, added));
        }
    }

    /// Makes `area` the part of the text that a search is limited to, or none.
    pub fn set_area(&mut self, area: Option<TextMarks>) {
        self.area = area;
    }

    /// Returns whether a kind that is drawn over those with `order` has a mark exactly at `range` of `text`. Kinds with a bar are not drawn there.
    pub fn has_mark_over(&self, text: &impl MarkedText, range: &Range<ByteOffset>, order: u32) -> bool {
        let over = self.kinds.iter().filter(|(kind, marks)| kind.order > order && kind.line_bar.is_none() && text.knows(marks));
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
        let is_drawn = |(kind, marks): &&(&'static TextMarkKind, TextMarks)| kind.line_bar.is_none() && text.knows(marks);
        let known: Vec<_> = self.kinds.iter().filter(is_drawn).map(|(kind, marks)| (kind, marks, text.map_from(marks))).collect();
        let mut drawn: Vec<ColoredMarks<(Row, Range<usize>)>> = known
            .iter()
            .map(|(kind, ..)| ColoredMarks {
                color: (kind.fill)(colors),
                border: kind.border.map(|border| border.map(|color| color(colors))),
                places: Vec::new(),
            })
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
        self.margin_icons_of_runs(text, lines.into_iter().map(|(row, line)| (row, line..LineIndex::new(line.get().saturating_add(1)))))
    }

    /// Returns what [`Self::margin_icons`] returns for runs of lines that one row stands for, each icon once for a run. The work for a run does not grow with
    /// its lines, but with the marks in it.
    pub fn margin_icons_of_runs<Row: Copy>(&self, text: &impl MarkedText, runs: impl IntoIterator<Item = (Row, Range<LineIndex>)>) -> Vec<(Row, &'static str)> {
        let with_icon: Vec<_> = self.known_kinds(text).filter_map(|(kind, marks)| Some((kind.margin_icon?, marks, text.map_from(marks)))).collect();
        if with_icon.is_empty() {
            return Vec::new();
        }
        let snapshot = text.snapshot();
        let mut icons = Vec::new();
        for (row, lines) in runs {
            let last = LineIndex::new(lines.end.get().saturating_sub(1));
            let (Some(start), Some(end)) = (snapshot.line_start(lines.start), snapshot.line_end(last)) else { continue };
            let begun = with_icon.iter().filter(|(_, marks, map)| marks.touching(start..end, map).iter().any(|mark| mark.start >= start));
            icons.extend(begun.map(|(icon, ..)| (row, *icon)));
        }
        icons
    }

    /// Returns the color of the bar in the margin ([`TextMarkKind::line_bar`]) for each of `runs` of lines of `text`, with what tells the run, for those in
    /// which a mark of a kind with one begins. Where several kinds have one, it is that of the kind drawn last. The work for a run does not grow with its
    /// lines.
    pub fn line_bars<Row: Copy>(
        &self,
        text: &impl MarkedText,
        runs: impl IntoIterator<Item = (Row, Range<LineIndex>)>,
        colors: &ThemeColors,
    ) -> Vec<(Row, ThemeColor, Option<LineTooltip>)> {
        let with_bar: Vec<_> = self
            .known_kinds(text)
            .rev()
            .filter_map(|(kind, marks)| {
                let color = kind.line_bar?.margin?(colors);
                let tooltip = self.words.iter().find(|(id, _)| *id == kind.id).and_then(|(_, words)| words.bar_tooltip.clone());
                Some((color, tooltip, marks, text.map_from(marks)))
            })
            .collect();
        if with_bar.is_empty() {
            return Vec::new();
        }
        let snapshot = text.snapshot();
        let mut bars = Vec::new();
        for (row, lines) in runs {
            let last = LineIndex::new(lines.end.get().saturating_sub(1));
            let (Some(start), Some(end)) = (snapshot.line_start(lines.start), snapshot.line_end(last)) else { continue };
            let uppermost = with_bar.iter().find(|(.., marks, map)| marks.touching(start..end, map).iter().any(|mark| mark.start >= start));
            bars.extend(uppermost.map(|(color, tooltip, ..)| (row, *color, tooltip.clone())));
        }
        bars
    }

    /// Returns the words ([`MarkWords::after_line`]) for behind each of `lines` of `text` in which a mark of a kind with some ends, with what tells the
    /// line. While no kind with marks has any, `lines` are not looked at.
    pub fn words_after_lines<Row: Copy>(&self, text: &impl MarkedText, lines: impl IntoIterator<Item = (Row, LineIndex)>) -> Vec<(Row, SharedString)> {
        let words_of = |kind: &TextMarkKind| self.words.iter().find(|(id, _)| *id == kind.id).and_then(|(_, words)| words.after_line.clone());
        self.after_lines(text, lines, words_of)
    }

    /// Returns the notes for behind each of `lines` of `text` in which a mark of a kind with one ends, with what tells the line. While no kind with marks has
    /// one, `lines` are not looked at.
    pub fn notes_after_lines<Row: Copy>(&self, text: &impl MarkedText, lines: impl IntoIterator<Item = (Row, LineIndex)>) -> Vec<(Row, &MarkNote)> {
        self.after_lines(text, lines, |kind| self.note_of(kind))
    }

    /// Returns the note of the uppermost kind that has one, and where the first mark of that kind ends in `text`, in view or not.
    pub fn placed_note(&self, text: &impl MarkedText) -> Option<(&MarkNote, ByteOffset)> {
        if self.notes.is_empty() {
            return None;
        }
        let mut with_note = self.known_kinds(text).filter_map(|(kind, marks)| Some((self.note_of(kind)?, marks)));
        let (note, marks) = with_note.next_back()?;
        let first = marks.first_from(ByteOffset::default(), text.map_from(marks))?;
        Some((note, first.end))
    }

    /// Returns the tooltip ([`MarkWords::icon_tooltip`]) of the margin icon `icon`, as [`Self::margin_icons`] tells it.
    pub fn icon_tooltip(&self, icon: &str) -> Option<SharedString> {
        let mut with_icon = self.kinds.iter().rev().filter(|(kind, _)| kind.margin_icon == Some(icon));
        with_icon.find_map(|(kind, _)| self.words.iter().find(|(id, _)| *id == kind.id)?.1.icon_tooltip.clone())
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

    /// Returns the marks of the lines with a bar in their column of the scroll bar ([`crate::LineBar::scroll_bar`]), as [`Self::in_scroll_bar`] returns the
    /// others.
    pub fn line_bars_in_scroll_bar(&self, colors: &ThemeColors) -> Vec<ColoredMarks<Range<f32>>> {
        let kinds = self.scroll_bar.iter().flat_map(ScrollBarMarks::places);
        kinds.filter_map(|(kind, places)| Some(ColoredMarks { color: kind.line_bar?.scroll_bar?(colors), border: None, places })).collect()
    }

    /// Returns what `of_kind` has for each of `lines` of `text` in which a mark of a kind with some ends, with what tells the line. While it has nothing for
    /// any kind with marks, `lines` are not looked at.
    fn after_lines<Row: Copy, Told: Clone>(
        &self,
        text: &impl MarkedText,
        lines: impl IntoIterator<Item = (Row, LineIndex)>,
        of_kind: impl Fn(&TextMarkKind) -> Option<Told>,
    ) -> Vec<(Row, Told)> {
        let telling: Vec<_> = self.known_kinds(text).filter_map(|(kind, marks)| Some((of_kind(kind)?, marks, text.map_from(marks)))).collect();
        if telling.is_empty() {
            return Vec::new();
        }
        let snapshot = text.snapshot();
        let mut told = Vec::new();
        for (row, line) in lines {
            let (Some(start), Some(end)) = (snapshot.line_start(line), snapshot.line_end(line)) else { continue };
            let is_end_here = |mark: &Range<ByteOffset>| (start..=end).contains(&mark.end);
            let ended = telling.iter().filter(|(_, marks, map)| marks.touching(start..end, map).iter().any(is_end_here));
            told.extend(ended.map(|(words, ..)| (row, words.clone())));
        }
        told
    }

    /// Returns the note of `kind`.
    fn note_of(&self, kind: &TextMarkKind) -> Option<&MarkNote> {
        self.notes.iter().find(|(id, _)| *id == kind.id).map(|(_, note)| note)
    }

    /// Returns whether `kind` has marks.
    fn has_marks(&self, kind: &TextMarkKind) -> bool {
        self.kinds.iter().any(|(known, _)| known.id == kind.id)
    }

    /// Returns the kinds that have marks which `text` knows, in the order in which they are drawn, each with its marks.
    fn known_kinds<'marks>(&'marks self, text: &impl MarkedText) -> impl DoubleEndedIterator<Item = (&'static TextMarkKind, &'marks TextMarks)> {
        self.kinds.iter().filter(|(_, marks)| text.knows(marks)).map(|(kind, marks)| (*kind, marks))
    }
}

#[cfg(test)]
#[path = "../tests/unit/surface_marks.rs"]
mod tests;
