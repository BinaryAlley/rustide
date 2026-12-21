//! The [`LineComparison`] type.

use std::{
    borrow::Cow,
    collections::{HashMap, HashSet},
    ops::Range,
};

use crate::{ComparedRow, LineIndex, TextSnapshot, shortest_changes::equal_pairs};

/// Two texts beside each other, line by line: equal lines are in the same row, and where one side has no line there is a gap.
///
/// Lines are equal when their texts are, with upper and lower case and all spaces; how a line ends does not count. Small texts, and large ones with few
/// changes, have as many equal lines beside each other as possible. With many changes there can be fewer, so that comparing always takes about as long as the
/// texts are. Comparing large texts still takes time, so it belongs on a background thread.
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
        let mut numbers = HashMap::new();
        let (left_lines, right_lines) = (numbered_lines(left, &mut numbers), numbered_lines(right, &mut numbers));
        let rows = rows_of(&left_lines, &right_lines, &matched_lines(&left_lines, &right_lines));
        let mut differences: Vec<Range<usize>> = Vec::new();
        for (index, _) in rows.iter().enumerate().filter(|(_, row)| !row.is_equal) {
            match differences.last_mut().filter(|last| last.end == index) {
                Some(last) => last.end = index + 1,
                None => differences.push(index..index + 1),
            }
        }
        Self { rows, differences }
    }

    /// Returns the rows from top to bottom.
    pub fn rows(&self) -> &[ComparedRow] {
        &self.rows
    }

    /// Returns the runs of neighboring rows that differ, from top to bottom.
    pub fn differences(&self) -> &[Range<usize>] {
        &self.differences
    }
}

/// Returns a number for each line of `text`, the same one for equal lines. `numbers` holds those given so far.
fn numbered_lines<'text>(text: &'text TextSnapshot, numbers: &mut HashMap<Cow<'text, str>, usize>) -> Vec<usize> {
    let mut lines: Vec<usize> = text
        .line_texts_above(LineIndex::new(text.line_count()))
        .map(|line| {
            let next = numbers.len();
            *numbers.entry(line).or_insert(next)
        })
        .collect();
    lines.reverse();
    lines
}

/// Returns the pairs of equal lines that are to be beside each other, from top to bottom.
fn matched_lines(left: &[usize], right: &[usize]) -> Vec<(usize, usize)> {
    // The lines both texts end with stay beside each other, so that a final empty line after the last line break is not paired with a blank line inside
    // the other text (a line break does not count; EDITOR-133).
    let suffix = left.iter().rev().zip(right.iter().rev()).take_while(|(one, other)| one == other).count();
    let left_part = left.get(..left.len().saturating_sub(suffix)).unwrap_or_default();
    let right_part = right.get(..right.len().saturating_sub(suffix)).unwrap_or_default();
    // A line that the other side does not have at all is never in a pair. Without those, texts with nothing in common are no work.
    let (left_lines, left_places) = lines_also_in(left_part, right_part);
    let (right_lines, right_places) = lines_also_in(right_part, left_part);
    let mut pairs: Vec<(usize, usize)> = equal_pairs(&left_lines, &right_lines)
        .into_iter()
        .filter_map(|(left_index, right_index)| left_places.get(left_index).copied().zip(right_places.get(right_index).copied()))
        .collect();
    pairs.extend((left.len() - suffix..left.len()).zip(right.len() - suffix..right.len()));
    pairs
}

/// Returns those of `lines` that are in `others` too, and the index that each of them has in `lines`.
fn lines_also_in(lines: &[usize], others: &[usize]) -> (Vec<usize>, Vec<usize>) {
    let known: HashSet<usize> = others.iter().copied().collect();
    lines.iter().enumerate().filter(|(_, line)| known.contains(line)).map(|(index, line)| (*line, index)).unzip()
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
