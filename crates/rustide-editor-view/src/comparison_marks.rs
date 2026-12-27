//! The [`ComparisonMarks`] type: where the differences of a compared text are in its vertical scroll bar (COMPARE-039).

use std::{cell::RefCell, ops::Range, rc::Rc, sync::Arc};

use rustide_editor::{DisplayMap, DisplayRow};
use rustide_text::{ComparedSide, LineIndex, TextComparison, TextVersion};

use crate::{change_tracking::ScrollBarLayout, comparison_state::lines_on, editor_geometry::mark_top};

/// Marks with what they were worked out for.
type PlacedMarks = (MarksPlace, Rc<[Range<f32>]>);

/// The marks in one scroll bar as they were worked out last, and what for.
#[derive(Debug, Default)]
pub(crate) struct ComparisonMarks(RefCell<Option<PlacedMarks>>);

/// What the marks are worked out for, beside the differences.
#[derive(Debug, Clone)]
struct MarksPlace {
    /// The version of the text.
    version: TextVersion,
    /// The rows with a hint above them.
    hints: Arc<[DisplayRow]>,
    /// The height of a hint, in heights of a row.
    hint_height: f32,
    /// The rows, the height of the bar and the least height of a mark.
    layout: ScrollBarLayout,
}

impl ComparisonMarks {
    /// Forgets the marks, because other differences were found.
    pub(crate) fn clear(&mut self) {
        self.0.get_mut().take();
    }

    /// Returns the marks for the text at `version` shown as `display`, from the top of the bar to the bottom, each from its top to its bottom. They are worked
    /// out again only when the text or the bar changed.
    pub(crate) fn places(&self, version: TextVersion, display: &DisplayMap, hint_height: f32, layout: ScrollBarLayout) -> Rc<[Range<f32>]> {
        let wanted = MarksPlace { version, hints: display.all_hint_rows(), hint_height, layout };
        if let Some((place, marks)) = &*self.0.borrow()
            && place.is_same(&wanted)
        {
            return Rc::clone(marks);
        }
        let marks: Rc<[Range<f32>]> = marks_of(display, hint_height, layout).into();
        self.0.replace(Some((wanted, Rc::clone(&marks))));
        marks
    }
}

impl MarksPlace {
    /// Returns whether `other` is the same place. The hints are compared as a whole, without a look at each.
    fn is_same(&self, other: &Self) -> bool {
        let is_hint_as_high = self.hint_height.to_bits() == other.hint_height.to_bits();
        self.version == other.version && Arc::ptr_eq(&self.hints, &other.hints) && is_hint_as_high && self.layout == other.layout
    }
}

/// The rows of a text and the bar that its differences are marked in.
struct MarkedBar<'text> {
    /// The rows of the text.
    display: &'text DisplayMap,
    /// The height of a hint, in heights of a row.
    hint_height: f32,
    /// The bar.
    layout: ScrollBarLayout,
}

impl MarkedBar<'_> {
    /// Returns where what is `offset` rows down is in the bar.
    fn place_of(&self, offset: f32) -> f32 {
        mark_top(offset, self.layout.rows, self.layout.visible, self.layout.track, self.layout.minimum).round()
    }

    /// Returns the top of the mark of `lines`.
    fn top(&self, lines: &Range<LineIndex>) -> f32 {
        self.place_of(self.display.offset_of_row(self.display.row_of_line(lines.start), self.hint_height))
    }

    /// Returns the bottom of the mark of `lines`.
    fn bottom(&self, lines: &Range<LineIndex>) -> f32 {
        let last = lines.end.get().saturating_sub(1).max(lines.start.get());
        let end = self.place_of(self.display.offset_of_row(self.display.row_of_line(LineIndex::new(last)), self.hint_height) + 1.0);
        end.max(self.top(lines) + self.layout.minimum)
    }
}

/// Returns the marks of the differences of the text that `display` shows, in a bar laid out as `layout`.
fn marks_of(display: &DisplayMap, hint_height: f32, layout: ScrollBarLayout) -> Vec<Range<f32>> {
    let Some(compared) = display.compared_rows() else { return Vec::new() };
    let bar = MarkedBar { display, hint_height, layout };
    gathered_marks(compared.comparison(), compared.side(), |lines| bar.top(lines), |lines| bar.bottom(lines))
}

/// Returns the marks of the differences of `comparison` that have lines on `side`, where `top` and `bottom` place the mark of lines, both farther down for
/// lines farther down. Marks that would overlap are one. The work grows with the height that the marks are in and not with the number of differences
/// (COMPARE-111).
pub(crate) fn gathered_marks(
    comparison: &TextComparison,
    side: ComparedSide,
    top: impl Fn(&Range<LineIndex>) -> f32,
    bottom: impl Fn(&Range<LineIndex>) -> f32,
) -> Vec<Range<f32>> {
    let mut marks: Vec<Range<f32>> = Vec::new();
    let mut index = 0_usize;
    while let Some(marked) = comparison.first_difference_with_lines(side, index)
        && let Some(difference) = comparison.difference(marked)
    {
        let lines = lines_on(&difference, side);
        let (mark_top, mark_bottom) = (top(&lines), bottom(&lines));
        match marks.last_mut() {
            Some(last) if mark_top < last.end => last.end = last.end.max(mark_bottom),
            Some(_) | None => marks.push(mark_top..mark_bottom),
        }
        // What ends within this mark would add nothing to it.
        index = first_from(comparison, side, marked.saturating_add(1), |below| bottom(below) > mark_bottom);
    }
    marks
}

/// Returns the number of the first difference from the number `start` on for whose lines on `side` `is_wanted` holds, as it does for all below it.
fn first_from(comparison: &TextComparison, side: ComparedSide, start: usize, is_wanted: impl Fn(&Range<LineIndex>) -> bool) -> usize {
    let (mut first, mut end) = (start, comparison.difference_count());
    while first < end {
        let middle = usize::midpoint(first, end);
        let is_found = comparison.difference(middle).is_some_and(|difference| is_wanted(&lines_on(&difference, side)));
        if is_found { end = middle } else { first = middle.saturating_add(1) }
    }
    first
}

#[cfg(test)]
#[path = "../tests/unit/comparison_marks.rs"]
mod tests;
