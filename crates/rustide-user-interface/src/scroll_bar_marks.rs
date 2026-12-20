//! The [`ScrollBarMarks`] type.

use std::ops::{Range, RangeInclusive};

use rustide_editor::{DisplayMap, DisplayRow, TextMarks};
use rustide_text::{ByteOffset, TextVersion};

use crate::{MarkedText, TextMarkKind, to_count, to_float};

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
    /// The height of the bar.
    height: f32,
    /// The height of a mark.
    mark_height: f32,
    /// For each kind that has marks in the bar, at which of its pixels from the top one begins.
    kinds: Vec<(&'static TextMarkKind, Vec<bool>)>,
}

impl ScrollBarMarks {
    /// Works out where those of `marks` that have a color in the scroll bar are in one that is `height` high, beside `text`.
    pub(crate) fn new(marks: &[(&'static TextMarkKind, TextMarks)], text: &impl MarkedText, height: f32, mark_height: f32) -> Self {
        let display = text.display_map().clone();
        let pixels = Pixels::new(&display, height, mark_height);
        let all_rows = 0..=display.row_count().saturating_sub(1);
        let kinds = with_place(marks, text)
            .map(|(kind, all)| {
                let mut begins = vec![false; pixels.last.saturating_add(1)];
                look_up(all, text, pixels, all_rows.clone(), &mut begins);
                (kind, begins)
            })
            .collect();
        Self { version: text.snapshot().version(), display, height, mark_height, kinds }
    }

    /// Brings the places up to date with `text`, when `marks` and everything else are the ones that they were worked out for. Returns whether they
    /// are.
    pub(crate) fn follow(&mut self, marks: &[(&'static TextMarkKind, TextMarks)], text: &impl MarkedText, height: f32, mark_height: f32) -> bool {
        let is_same_bar = self.height.to_bits() == height.to_bits() && self.mark_height.to_bits() == mark_height.to_bits();
        if !is_same_bar || self.display != *text.display_map() || with_place(marks, text).count() != self.kinds.len() {
            return false;
        }
        let Some(change) = text.change_since(self.version) else { return true };
        self.version = text.snapshot().version();
        // As there are as many lines as before, those before and behind the edited ones are where they were.
        let snapshot = text.snapshot();
        let row_of = |offset: ByteOffset| self.display.row_of_line(snapshot.line_of(offset)).get();
        let edited_rows = row_of(change.start)..=row_of(change.new_end);
        let pixels = Pixels::new(&self.display, height, mark_height);
        for ((_, all), (_, begins)) in with_place(marks, text).zip(&mut self.kinds) {
            look_up(all, text, pixels, edited_rows.clone(), begins);
        }
        true
    }

    /// Returns the places of each kind, from their top to their bottom. Marks that touch are one.
    pub(crate) fn places(&self) -> impl Iterator<Item = (&'static TextMarkKind, Vec<Range<f32>>)> {
        self.kinds.iter().map(|(kind, begins)| {
            let mut places: Vec<Range<f32>> = Vec::new();
            for (pixel, _) in begins.iter().enumerate().filter(|(_, begins_here)| **begins_here) {
                let top = to_float(pixel);
                match places.last_mut() {
                    Some(last) if top <= last.end => last.end = top + self.mark_height,
                    Some(_) | None => places.push(top..top + self.mark_height),
                }
            }
            (*kind, places)
        })
    }
}

/// Returns the kinds of `marks` that `text` can place and that have a color in the scroll bar.
fn with_place<'marks>(
    marks: &'marks [(&'static TextMarkKind, TextMarks)],
    text: &impl MarkedText,
) -> impl Iterator<Item = (&'static TextMarkKind, &'marks TextMarks)> {
    marks.iter().filter(|(kind, all)| kind.scroll_bar.is_some() && text.knows(all)).map(|(kind, all)| (*kind, all))
}

/// Which pixels of the scroll bar match which rows of the document.
#[derive(Debug, Clone, Copy)]
struct Pixels {
    /// The last row.
    last_row: usize,
    /// The pixel where the mark of the last row begins.
    last: usize,
}

impl Pixels {
    /// Returns the pixels of a bar that is `height` high beside the rows of `display`, for marks that are `mark_height` high.
    fn new(display: &DisplayMap, height: f32, mark_height: f32) -> Self {
        Self { last_row: display.row_count().saturating_sub(1), last: to_count((height - mark_height).floor()) }
    }

    /// Returns the pixel where a mark of `row` begins.
    fn of_row(self, row: usize) -> usize {
        to_count((to_float(row) / to_float(self.last_row.max(1)) * to_float(self.last)).round()).min(self.last)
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
fn look_up(marks: &TextMarks, text: &impl MarkedText, pixels: Pixels, rows: RangeInclusive<usize>, begins: &mut [bool]) {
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
