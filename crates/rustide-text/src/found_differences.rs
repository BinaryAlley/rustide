//! The [`FoundDifferences`] type.

use std::{
    borrow::Cow,
    ops::Range,
    sync::atomic::{AtomicBool, Ordering},
};

use crate::{
    ComparedSide, LineComparison, LineIndex, TextDifference, TextSnapshot, WhiteSpaceAtEnds,
    changed_words::{WordMark, changed_words},
    equal_fold::EqualFold,
    line_comparison::lines_of,
    shortest_changes::equal_pairs_until,
};

/// What comparing two texts found. It holds only what differs: all between two differences is equal.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct FoundDifferences {
    /// The left text.
    pub(crate) left: TextSnapshot,
    /// The right text.
    pub(crate) right: TextSnapshot,
    /// What white space at the ends of lines meant.
    pub(crate) white_space: WhiteSpaceAtEnds,
    /// The differences in order, with at least one equal row between two of them.
    pub(crate) differences: Vec<Stretch>,
    /// How many rows there are.
    pub(crate) row_count: usize,
    /// The numbers of the differences that have lines of the left text, in order.
    with_removed: Vec<usize>,
    /// The numbers of those that have lines of the right text, in order.
    with_added: Vec<usize>,
    /// For each difference, how many lines of the left text are in it and those above it.
    removed_through: Vec<usize>,
    /// For each stretch of equal lines, the one above the first difference first, how many rows the summary saves in it and those above it.
    saved_through: Vec<usize>,
    /// How many lines of the right text are in differences.
    added_count: usize,
    /// The marks of changed words in the left text, in order.
    left_words: Vec<Range<usize>>,
    /// The marks of changed words in the right text, in order.
    right_words: Vec<Range<usize>>,
    /// The lines of the left text that are equal to their partner only because white space is ignored, in order.
    pub(crate) hidden_lines: Vec<usize>,
}

impl FoundDifferences {
    /// Compares `left` with `right`, or returns `None` when `is_stopped` is set before that is done.
    pub(crate) fn try_new(left: &TextSnapshot, right: &TextSnapshot, white_space: WhiteSpaceAtEnds, is_stopped: &AtomicBool) -> Option<Self> {
        let is_stopped = || is_stopped.load(Ordering::Relaxed);
        let find = |one: &[usize], other: &[usize]| equal_pairs_until(one, other, is_stopped);
        let (left_lines, right_lines) = (lines_of(left, is_stopped), lines_of(right, is_stopped));
        if is_stopped() {
            return None;
        }
        let comparison = LineComparison::of_lines(&left_lines, &right_lines, white_space, find);
        let differences = stretches_of(&comparison);
        let (mut left_words, mut right_words) = (Vec::new(), Vec::new());
        for difference in &differences {
            if is_stopped() {
                return None;
            }
            let removed = left_lines.get(difference.left.clone()).unwrap_or_default();
            let added = right_lines.get(difference.right.clone()).unwrap_or_default();
            let (left_marks, right_marks) = changed_words(removed, added, white_space, is_stopped);
            append_marks(&mut left_words, left, difference.left.start, &left_marks);
            append_marks(&mut right_words, right, difference.right.start, &right_marks);
        }
        let hidden_lines = match white_space {
            WhiteSpaceAtEnds::Counted => Vec::new(),
            WhiteSpaceAtEnds::Ignored => hidden_lines(&comparison, &left_lines, &right_lines),
        };
        if is_stopped() {
            return None;
        }
        let row_count = comparison.rows().len();
        let mut removed = 0;
        let count_removed = |difference: &Stretch| {
            removed += difference.left.len();
            removed
        };
        let removed_through = differences.iter().map(count_removed).collect();
        let saved_through = saved_through(&differences, left.line_count());
        let added_count = differences.iter().map(|difference| difference.right.len()).sum();
        let with_lines = |side: ComparedSide| {
            let numbered = differences.iter().enumerate();
            numbered.filter(|(_, difference)| !difference.lines(side).is_empty()).map(|(number, _)| number).collect()
        };
        let (with_removed, with_added) = (with_lines(ComparedSide::Left), with_lines(ComparedSide::Right));
        let (left, right) = (left.clone(), right.clone());
        Some(Self {
            left,
            right,
            white_space,
            differences,
            row_count,
            with_removed,
            with_added,
            removed_through,
            saved_through,
            added_count,
            left_words,
            right_words,
            hidden_lines,
        })
    }

    /// Returns the text on `side`.
    pub(crate) const fn text(&self, side: ComparedSide) -> &TextSnapshot {
        match side {
            ComparedSide::Left => &self.left,
            ComparedSide::Right => &self.right,
        }
    }

    /// Returns how many lines on `side` are in differences.
    pub(crate) fn changed_line_count(&self, side: ComparedSide) -> usize {
        match side {
            ComparedSide::Left => self.removed_before(self.differences.len()),
            ComparedSide::Right => self.added_count,
        }
    }

    /// Returns how many lines of the left text are in the differences above the one with the number `index`.
    pub(crate) fn removed_before(&self, index: usize) -> usize {
        index.checked_sub(1).and_then(|last| self.removed_through.get(last)).copied().unwrap_or_default()
    }

    /// Returns how many rows the summary saves above the stretch of equal lines number `index`, which is the one above the difference with that number.
    pub(crate) fn folded_before(&self, index: usize) -> usize {
        index.checked_sub(1).and_then(|last| self.saved_through.get(last)).copied().unwrap_or_default()
    }

    /// Returns the number of the first difference from the number `index` on that has lines on `side`.
    pub(crate) fn first_with_lines(&self, side: ComparedSide, index: usize) -> Option<usize> {
        let with_lines = match side {
            ComparedSide::Left => &self.with_removed,
            ComparedSide::Right => &self.with_added,
        };
        with_lines.get(with_lines.partition_point(|number| *number < index)).copied()
    }

    /// Returns how many lines on `side` the differences with the numbers `indexes` have.
    pub(crate) fn line_count_in(&self, side: ComparedSide, indexes: Range<usize>) -> usize {
        self.differences.get(indexes).unwrap_or_default().iter().map(|stretch| stretch.lines(side).len()).sum()
    }

    /// Returns the marks on `side` that touch the bytes `range` of its text.
    pub(crate) fn words_in(&self, side: ComparedSide, range: &Range<usize>) -> &[Range<usize>] {
        let words = match side {
            ComparedSide::Left => &self.left_words,
            ComparedSide::Right => &self.right_words,
        };
        let start = words.partition_point(|word| word.end < range.start);
        let end = words.partition_point(|word| word.start <= range.end);
        words.get(start..end).unwrap_or_default()
    }
}

/// Neighboring lines of both texts, and their rows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub(crate) struct Stretch {
    /// The lines of the left text.
    pub(crate) left: Range<usize>,
    /// The lines of the right text.
    pub(crate) right: Range<usize>,
    /// The rows of both.
    pub(crate) rows: Range<usize>,
}

impl Stretch {
    /// Returns the lines on `side`.
    pub(crate) const fn lines(&self, side: ComparedSide) -> &Range<usize> {
        match side {
            ComparedSide::Left => &self.left,
            ComparedSide::Right => &self.right,
        }
    }

    /// Returns this difference for callers of the crate.
    pub(crate) const fn to_difference(&self) -> TextDifference {
        TextDifference {
            rows: self.rows.start..self.rows.end,
            left_lines: LineIndex::new(self.left.start)..LineIndex::new(self.left.end),
            right_lines: LineIndex::new(self.right.start)..LineIndex::new(self.right.end),
        }
    }
}

/// Returns, for each stretch of equal lines around `differences`, how many rows the summary saves in it and those above it. The left text has `line_count`
/// lines.
fn saved_through(differences: &[Stretch], line_count: usize) -> Vec<usize> {
    let starts = differences.iter().map(|difference| difference.left.start).chain([line_count]);
    let ends = [0].into_iter().chain(differences.iter().map(|difference| difference.left.end));
    let mut saved = 0;
    let count_saved = |(index, (start, end)): (usize, (usize, usize))| {
        saved += EqualFold::new(start - end, index, differences.len()).saved();
        saved
    };
    starts.zip(ends).enumerate().map(count_saved).collect()
}

/// Returns the differences of `comparison` with their lines.
fn stretches_of(comparison: &LineComparison) -> Vec<Stretch> {
    let (mut left, mut right, mut row) = (0, 0, 0);
    let mut stretches = Vec::with_capacity(comparison.differences().len());
    for rows in comparison.differences() {
        let equal_count = rows.start - row;
        let rows_of_difference = comparison.rows().get(rows.clone()).unwrap_or_default();
        let (left_start, right_start) = (left + equal_count, right + equal_count);
        left = left_start + rows_of_difference.iter().filter(|compared| compared.left.is_some()).count();
        right = right_start + rows_of_difference.iter().filter(|compared| compared.right.is_some()).count();
        row = rows.end;
        stretches.push(Stretch { left: left_start..left, right: right_start..right, rows: rows.clone() });
    }
    stretches
}

/// Adds `marks`, which are in the lines of `text` from `first_line` on, to `words`.
fn append_marks(words: &mut Vec<Range<usize>>, text: &TextSnapshot, first_line: usize, marks: &[WordMark]) {
    for marks_of_line in marks.chunk_by(|one, other| one.line == other.line) {
        let line = marks_of_line.first().and_then(|mark| text.line_start(LineIndex::new(first_line + mark.line)));
        let Some(start) = line else { continue };
        words.extend(marks_of_line.iter().map(|mark| start.get() + mark.range.start..start.get() + mark.range.end));
    }
}

/// Returns the lines of `left` that `comparison` has as equal to one of `right`, but whose texts differ.
fn hidden_lines(comparison: &LineComparison, left: &[Cow<'_, str>], right: &[Cow<'_, str>]) -> Vec<usize> {
    let pairs = comparison.rows().iter().filter(|row| row.is_equal).filter_map(|row| row.left.zip(row.right));
    pairs.filter(|(one, other)| left.get(one.get()) != right.get(other.get())).map(|(one, _)| one.get()).collect()
}
