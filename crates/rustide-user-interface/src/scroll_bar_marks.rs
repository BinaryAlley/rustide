//! The [`ScrollBarMarks`] type.

use std::ops::{Range, RangeInclusive};

use rustide_editor::{DisplayMap, DisplayRow, TextMarks};
use rustide_text::{ByteOffset, TextVersion};

use crate::{MarkTrack, MarkedText, TextMarkKind, to_count, to_float};

/// Where the marks of features are in the vertical scroll bar (QUICKFIND-014): each at the place that matches its row in the document, as the caret's is
/// (EDITOR-037).
///
/// A mark begins at a whole pixel, so at most as many marks are looked up as the bar has pixels, however many there are in the text. After an edit that leaves
/// the number of lines as it is, such as typing a letter, only those of the edited lines are looked up again.
#[derive(Debug)]
pub(crate) struct ScrollBarMarks {
    /// The version of the text.
    version: TextVersion,
    /// Which lines were shown as which rows.
    display: DisplayMap,
    /// The part of the bar that they are in.
    track: MarkTrack,
    /// For each kind that has marks in the bar, at which of its pixels from the top one begins.
    kinds: Vec<(&'static TextMarkKind, Vec<bool>)>,
}

impl ScrollBarMarks {
    /// Works out where those of `marks` that have a color in the scroll bar are in `track`, beside `text`.
    pub(crate) fn new(marks: &[(&'static TextMarkKind, TextMarks)], text: &impl MarkedText, track: MarkTrack) -> Self {
        let display = text.display_map().clone();
        let all_rows = 0..=display.row_count().saturating_sub(1);
        let kinds = with_place(marks, text)
            .map(|(kind, all)| {
                let pixels = Pixels::new(&display, track_of(track, kind));
                let mut begins = vec![false; pixels.last.saturating_add(1)];
                look_up(all, text, pixels, all_rows.clone(), &mut begins);
                (kind, begins)
            })
            .collect();
        Self { version: text.snapshot().version(), display, track, kinds }
    }

    /// Brings the places up to date with `text`, when `marks` and everything else are the ones that they were worked out for. Returns whether they
    /// are.
    pub(crate) fn follow(&mut self, marks: &[(&'static TextMarkKind, TextMarks)], text: &impl MarkedText, track: MarkTrack) -> bool {
        if self.track != track || self.display != *text.display_map() || with_place(marks, text).count() != self.kinds.len() {
            return false;
        }
        let Some(change) = text.change_since(self.version) else { return true };
        self.version = text.snapshot().version();
        // As there are as many lines as before, those before and behind the edited ones are where they were.
        let snapshot = text.snapshot();
        let row_of = |offset: ByteOffset| self.display.row_of_line(snapshot.line_of(offset)).get();
        let edited_rows = row_of(change.start)..=row_of(change.new_end);
        for ((kind, all), (_, begins)) in with_place(marks, text).zip(&mut self.kinds) {
            look_up(all, text, Pixels::new(&self.display, track_of(track, kind)), edited_rows.clone(), begins);
        }
        true
    }

    /// Returns the places of each kind, from their top to their bottom. Marks that touch are one.
    pub(crate) fn places(&self) -> impl Iterator<Item = (&'static TextMarkKind, Vec<Range<f32>>)> {
        self.kinds.iter().map(|(kind, begins)| {
            let height = track_of(self.track, kind).mark_height;
            let mut places: Vec<Range<f32>> = Vec::new();
            for (pixel, _) in begins.iter().enumerate().filter(|(_, begins_here)| **begins_here) {
                let top = self.track.top.round() + to_float(pixel);
                match places.last_mut() {
                    Some(last) if top <= last.end => last.end = top + height,
                    Some(_) | None => places.push(top..top + height),
                }
            }
            (*kind, places)
        })
    }
}

/// Returns `track` with the height that a mark of `kind` has.
const fn track_of(track: MarkTrack, kind: &TextMarkKind) -> MarkTrack {
    if kind.line_bar.is_some() { MarkTrack { mark_height: track.line_mark_height, ..track } } else { track }
}

/// Returns the kinds of `marks` that `text` can place and that have a color in the scroll bar.
fn with_place<'marks>(
    marks: &'marks [(&'static TextMarkKind, TextMarks)],
    text: &impl MarkedText,
) -> impl Iterator<Item = (&'static TextMarkKind, &'marks TextMarks)> {
    let has_place = |kind: &TextMarkKind| kind.scroll_bar.is_some() || kind.line_bar.is_some_and(|bar| bar.scroll_bar.is_some());
    marks.iter().filter(move |(kind, all)| has_place(kind) && text.knows(all)).map(|(kind, all)| (*kind, all))
}

/// Which pixels of the scroll bar match which rows of the document.
#[derive(Debug, Clone, Copy)]
struct Pixels<'display> {
    /// Which lines are shown as which rows.
    display: &'display DisplayMap,
    /// How high a hint between the rows is, in heights of a row.
    hint_height: f32,
    /// The last row.
    last_row: usize,
    /// The pixel where the mark of the last row begins.
    last: usize,
}

impl<'display> Pixels<'display> {
    /// Returns the pixels of `track` beside the rows of `display`.
    fn new(display: &'display DisplayMap, track: MarkTrack) -> Self {
        let last = to_count((track.height - track.mark_height).floor());
        Self { display, hint_height: track.hint_height, last_row: display.row_count().saturating_sub(1), last }
    }

    /// Returns the pixel where a mark of `row` begins.
    fn of_row(self, row: usize) -> usize {
        let offset_of = |number: usize| self.display.offset_of_row(DisplayRow::new(number), self.hint_height);
        to_count((offset_of(row) / offset_of(self.last_row).ceil().max(1.0) * to_float(self.last)).round()).min(self.last)
    }

    /// Returns the first row whose mark begins at `pixel` or below it, or the row behind the last when there is none.
    fn first_row_at(self, pixel: usize) -> usize {
        let (mut first, mut end) = (0, self.last_row.saturating_add(1));
        while first < end {
            let middle = usize::midpoint(first, end);
            if self.of_row(middle) < pixel { first = middle.saturating_add(1) } else { end = middle }
        }
        first
    }
}

/// Looks up at which of `pixels` a mark of `rows` begins, and notes it in `begins`, whose other pixels stay as they are.
fn look_up(marks: &TextMarks, text: &impl MarkedText, pixels: Pixels<'_>, rows: RangeInclusive<usize>, begins: &mut [bool]) {
    let (snapshot, display, map) = (text.snapshot(), text.display_map(), text.map_from(marks));
    let (first, last) = (pixels.of_row(*rows.start()), pixels.of_row(*rows.end()));
    if let Some(looked_up) = begins.get_mut(first..=last) {
        looked_up.fill(false);
    }
    let mut next_pixel = first;
    while next_pixel <= last {
        let row = pixels.first_row_at(next_pixel);
        if row > pixels.last_row {
            break;
        }
        let Some(start) = snapshot.line_start(display.line_of_row(DisplayRow::new(row))) else { break };
        let Some(mark) = marks.first_from(start, &map) else { break };
        let pixel = pixels.of_row(display.row_of_line(snapshot.line_of(mark.start)).get());
        if pixel > last {
            break;
        }
        if let Some(begins_here) = begins.get_mut(pixel) {
            *begins_here = true;
        }
        next_pixel = pixel.max(next_pixel).saturating_add(1);
    }
}

#[cfg(test)]
#[path = "../tests/unit/scroll_bar_marks.rs"]
mod tests;
