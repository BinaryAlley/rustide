//! The [`LineComparison`] type.

use std::{borrow::Cow, collections::HashMap, ops::Range};

use crate::{
    ComparedRow, LineIndex, TextSnapshot, WhiteSpaceAtEnds,
    shortest_changes::{equal_pairs, matched_elements},
};

/// Two texts beside each other, line by line: equal lines are in the same row, and where one side has no line there is a gap.
///
/// Lines are equal when their texts are, with upper and lower case and all spaces; how a line ends does not count. Small texts, and large ones with few
/// changes, have as many equal lines beside each other as possible. With many changes there can be fewer, so that comparing always takes about as long as the
/// texts are. Comparing large texts still takes time, so it belongs on a background thread. [`crate::TextComparison`] adds the changed words, and more.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineComparison {
    /// The rows, with every line of both texts in order.
    rows: Vec<ComparedRow>,
    /// The runs of rows that differ.
    differences: Vec<Range<usize>>,
}

impl LineComparison {
    /// Compares `left` with `right`.
    pub fn new(left: &TextSnapshot, right: &TextSnapshot) -> Self {
        Self::of_lines(&lines_of(left, || false), &lines_of(right, || false), WhiteSpaceAtEnds::Counted, equal_pairs)
    }

    /// Returns the rows from top to bottom.
    pub fn rows(&self) -> &[ComparedRow] {
        &self.rows
    }

    /// Returns the runs of neighboring rows that differ, from top to bottom.
    pub fn differences(&self) -> &[Range<usize>] {
        &self.differences
    }

    /// Compares the texts with the lines `left` and `right`. `find` returns the pairs of equal elements of two sequences.
    pub(crate) fn of_lines(
        left: &[Cow<'_, str>],
        right: &[Cow<'_, str>],
        white_space: WhiteSpaceAtEnds,
        find: impl Fn(&[usize], &[usize]) -> Vec<(usize, usize)>,
    ) -> Self {
        let mut numbers = HashMap::new();
        let (left_lines, right_lines) = (numbered_lines(left, white_space, &mut numbers), numbered_lines(right, white_space, &mut numbers));
        let rows = rows_of(&left_lines, &right_lines, &matched_elements(&left_lines, &right_lines, find));
        let mut differences: Vec<Range<usize>> = Vec::new();
        for (index, _) in rows.iter().enumerate().filter(|(_, row)| !row.is_equal) {
            match differences.last_mut().filter(|last| last.end == index) {
                Some(last) => last.end = index + 1,
                None => differences.push(index..index + 1),
            }
        }
        Self { rows, differences }
    }
}

/// Returns the lines of `text` without their line breaks, or only some of them once `is_stopped` says so.
pub(crate) fn lines_of(text: &TextSnapshot, is_stopped: impl Fn() -> bool) -> Vec<Cow<'_, str>> {
    let mut lines: Vec<Cow<'_, str>> = text.line_texts_above(LineIndex::new(text.line_count())).take_while(|_| !is_stopped()).collect();
    lines.reverse();
    lines
}

/// Returns a number for each of `lines`, the same one for equal lines. `numbers` holds those given so far.
fn numbered_lines<'text>(lines: &'text [Cow<'_, str>], white_space: WhiteSpaceAtEnds, numbers: &mut HashMap<&'text str, usize>) -> Vec<usize> {
    let number_of = |line: &'text Cow<'_, str>| {
        let next = numbers.len();
        *numbers.entry(line.get(white_space.compared_part(line)).unwrap_or_default()).or_insert(next)
    };
    lines.iter().map(number_of).collect()
}

/// Returns the rows for `left` and `right` with the lines of each of `pairs` beside each other. What is between two pairs is beside each other from its first
/// line on, with gaps at the end of the shorter side.
fn rows_of(left: &[usize], right: &[usize], pairs: &[(usize, usize)]) -> Vec<ComparedRow> {
    let mut rows = Vec::with_capacity(left.len().max(right.len()));
    let (mut left_start, mut right_start) = (0, 0);
    for (left_end, right_end) in pairs.iter().copied().chain([(left.len(), right.len())]) {
        let (left_count, right_count) = (left_end - left_start, right_end - right_start);
        for offset in 0..left_count.max(right_count) {
            let (left_index, right_index) = (left_start + offset, right_start + offset);
            rows.push(ComparedRow {
                left: (offset < left_count).then(|| LineIndex::new(left_index)),
                right: (offset < right_count).then(|| LineIndex::new(right_index)),
                is_equal: offset < left_count.min(right_count) && left.get(left_index) == right.get(right_index),
            });
        }
        if left_end < left.len() && right_end < right.len() {
            rows.push(ComparedRow { left: Some(LineIndex::new(left_end)), right: Some(LineIndex::new(right_end)), is_equal: true });
        }
        (left_start, right_start) = (left_end + 1, right_end + 1);
    }
    rows
}

#[cfg(test)]
#[path = "../tests/unit/line_comparison.rs"]
mod tests;
