//! The [`TextComparison`] type.

use std::{
    ops::Range,
    sync::{Arc, atomic::AtomicBool},
};

use crate::{
    ByteOffset, ComparedRow, ComparedSide, LineIndex, TextDifference, TextSnapshot, WhiteSpaceAtEnds,
    found_differences::{FoundDifferences, Stretch},
};

/// Everything that a view of two versions of a text shows: their lines side by side, the differences, and the changed words in them.
///
/// Lines are beside each other as in a [`crate::LineComparison`], which finds them. Working it out takes about as long as the texts are, so it belongs on a
/// background thread; whatever is asked afterwards takes no longer for long texts than for short ones, so that a view asks for the rows it shows and no others.
/// Cloning it is cheap.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextComparison {
    /// What was found.
    found: Arc<FoundDifferences>,
}

impl TextComparison {
    /// Compares `left` with `right`. Returns `None` when `is_stopped` is set before it is done, which it notices soon.
    pub fn try_new(left: &TextSnapshot, right: &TextSnapshot, white_space: WhiteSpaceAtEnds, is_stopped: &AtomicBool) -> Option<Self> {
        Some(Self { found: Arc::new(FoundDifferences::try_new(left, right, white_space, is_stopped)?) })
    }

    /// Returns the text on `side`, whose version this comparison is for.
    pub fn text(&self, side: ComparedSide) -> &TextSnapshot {
        self.found.text(side)
    }

    /// Returns how many rows there are.
    pub fn row_count(&self) -> usize {
        self.found.row_count
    }

    /// Returns the row number `index` from the top, or `None` past the last one.
    pub fn row(&self, index: usize) -> Option<ComparedRow> {
        if index >= self.row_count() {
            return None;
        }
        let next = self.first_difference_after(index);
        if let Some(stretch) = self.stretch(next).filter(|stretch| stretch.rows.start <= index) {
            let line_in = |lines: &Range<usize>| Some(lines.start + (index - stretch.rows.start)).filter(|line| *line < lines.end).map(LineIndex::new);
            return Some(ComparedRow { left: line_in(&stretch.left), right: line_in(&stretch.right), is_equal: false });
        }
        let before = self.stretch_before(next);
        let distance = index - before.rows.end;
        Some(ComparedRow { left: Some(LineIndex::new(before.left.end + distance)), right: Some(LineIndex::new(before.right.end + distance)), is_equal: true })
    }

    /// Returns the row that `line` of the text on `side` is in, or `None` past its last line.
    pub fn row_of(&self, side: ComparedSide, line: LineIndex) -> Option<usize> {
        if line.get() >= self.text(side).line_count() {
            return None;
        }
        let next = self.first_difference_where(|stretch| stretch.lines(side).end > line.get());
        if let Some(stretch) = self.stretch(next).filter(|stretch| stretch.lines(side).start <= line.get()) {
            return Some(stretch.rows.start + (line.get() - stretch.lines(side).start));
        }
        let before = self.stretch_before(next);
        Some(before.rows.end + (line.get() - before.lines(side).end))
    }

    /// Returns how many differences there are.
    pub fn difference_count(&self) -> usize {
        self.found.differences.len()
    }

    /// Returns the difference number `index` from the top, or `None` past the last one.
    pub fn difference(&self, index: usize) -> Option<TextDifference> {
        self.stretch(index).map(|stretch| stretch.to_difference())
    }

    /// Returns the number of the first difference that ends below the row `row`, which can be in it; [`Self::difference_count`] when there is none.
    pub fn first_difference_after(&self, row: usize) -> usize {
        self.first_difference_where(|stretch| stretch.rows.end > row)
    }

    /// Returns how many lines on `side` are in differences: the removed ones or the added ones.
    pub fn changed_line_count(&self, side: ComparedSide) -> usize {
        self.found.differences.iter().map(|stretch| stretch.lines(side).len()).sum()
    }

    /// Returns how many lines are equal only because white space at their ends is ignored.
    pub fn hidden_line_count(&self) -> usize {
        self.found.hidden_lines.len()
    }

    /// Returns the changed words of `line` of the text on `side` in order, counted from the start of the line. A line in a difference that has none is removed
    /// or added as a whole, or its difference was not compared by word.
    pub fn changed_words(&self, side: ComparedSide, line: LineIndex) -> Vec<Range<ByteOffset>> {
        let text = self.text(side);
        let Some((start, end)) = text.line_start(line).zip(text.line_end(line)) else { return Vec::new() };
        let line_range = start.get()..end.get();
        let words = self.found.words_in(side, &line_range).iter();
        words
            .map(|word| word.start.max(line_range.start)..word.end.min(line_range.end))
            .filter(|word| !word.is_empty())
            .map(|word| ByteOffset::new(word.start - line_range.start)..ByteOffset::new(word.end - line_range.start))
            .collect()
    }

    /// Returns the difference number `index`.
    fn stretch(&self, index: usize) -> Option<Stretch> {
        self.found.differences.get(index).cloned()
    }

    /// Returns the difference before the one with the number `index`, or an empty one at the start of the texts.
    fn stretch_before(&self, index: usize) -> Stretch {
        index.checked_sub(1).and_then(|before| self.stretch(before)).unwrap_or_default()
    }

    /// Returns the number of the first difference that `is_wanted` holds for, as it does for all after it, or how many there are.
    fn first_difference_where(&self, is_wanted: impl Fn(&Stretch) -> bool) -> usize {
        let (mut start, mut end) = (0, self.difference_count());
        while start < end {
            let middle = start.midpoint(end);
            if self.stretch(middle).is_some_and(|stretch| is_wanted(&stretch)) { end = middle } else { start = middle + 1 }
        }
        start
    }
}

#[cfg(test)]
#[path = "../tests/unit/text_comparison.rs"]
mod tests;
