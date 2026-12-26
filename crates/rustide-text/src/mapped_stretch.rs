//! The [`MappedStretch`] type.

use std::ops::Range;

use crate::{
    ComparedSide,
    found_differences::{FoundDifferences, Stretch},
    side_mapping::LineSplice,
};

/// A stretch of compared texts in which lines went or came since. Everything between two of them only moved.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct MappedStretch {
    /// Its lines and rows when they were compared.
    pub(crate) compared: Stretch,
    /// Its lines and rows now, all of them one difference. It is empty when nothing is left of it on either side.
    pub(crate) current: Stretch,
    /// The numbers of the found differences that it has taken in.
    pub(crate) differences: Range<usize>,
    /// The number of its difference now, or that of the next one when it is empty.
    pub(crate) first_index: usize,
    /// How many lines of the left text are in differences above it now.
    pub(crate) removed_before: usize,
}

impl MappedStretch {
    /// Returns the stretches of `found` in which lines went or came, in order.
    pub(crate) fn all(found: &FoundDifferences, left: &[LineSplice], right: &[LineSplice]) -> Vec<Self> {
        let on_the_left = left.iter().map(|splice| Change::new(found, ComparedSide::Left, splice));
        let on_the_right = right.iter().map(|splice| Change::new(found, ComparedSide::Right, splice));
        let mut changes: Vec<Change> = on_the_left.chain(on_the_right).collect();
        changes.sort_by_key(|change| (change.compared.rows.start, change.compared.rows.end));
        let mut stretches: Vec<Self> = Vec::new();
        for change in joined(changes) {
            stretches.push(Self::after(found, stretches.last(), change));
        }
        stretches
    }

    /// Returns the number of the first difference below this stretch.
    pub(crate) fn next_index(&self) -> usize {
        self.first_index + usize::from(!self.current.rows.is_empty())
    }

    /// Returns how many lines of the left text are now in the differences above the one that was found as number `found_index`, below this stretch and above
    /// the next.
    pub(crate) fn removed_above(&self, found: &FoundDifferences, found_index: usize) -> usize {
        self.removed_before + self.current.left.len() + (found.removed_before(found_index) - found.removed_before(self.differences.end))
    }

    /// Returns where `stretch`, which was found below this one and above the next, is now.
    pub(crate) const fn moved(&self, stretch: &Stretch) -> Stretch {
        Stretch {
            left: moved(&stretch.left, self.compared.left.end, self.current.left.end),
            right: moved(&stretch.right, self.compared.right.end, self.current.right.end),
            rows: moved(&stretch.rows, self.compared.rows.end, self.current.rows.end),
        }
    }

    /// Creates the stretch for `change`, below `before`.
    fn after(found: &FoundDifferences, before: Option<&Self>, change: Change) -> Self {
        let Change { compared, differences, left, right } = change;
        let start = before.map_or_else(|| compared.clone(), |before| before.moved(&compared));
        let left_count = compared.left.len() + left.added - left.removed;
        let right_count = compared.right.len() + right.added - right.removed;
        let current = Stretch {
            left: start.left.start..start.left.start + left_count,
            right: start.right.start..start.right.start + right_count,
            rows: start.rows.start..start.rows.start + left_count.max(right_count),
        };
        let first_index = before.map_or(differences.start, |before| before.next_index() + (differences.start - before.differences.end));
        let removed_before = before.map_or_else(|| found.removed_before(differences.start), |before| before.removed_above(found, differences.start));
        Self { compared, current, differences, first_index, removed_before }
    }
}

/// How many lines of one side went and came.
#[derive(Debug, Clone, Copy, Default)]
struct LineCounts {
    /// How many went.
    removed: usize,
    /// How many came.
    added: usize,
}

impl LineCounts {
    /// Returns the sum of both.
    const fn and(self, other: Self) -> Self {
        Self { removed: self.removed + other.removed, added: self.added + other.added }
    }
}

/// A stretch that changed, before it is known where it is now.
#[derive(Debug)]
struct Change {
    /// Its lines and rows when they were compared. Differences that it touches are in it as a whole.
    compared: Stretch,
    /// The numbers of these differences.
    differences: Range<usize>,
    /// What changed on the left.
    left: LineCounts,
    /// What changed on the right.
    right: LineCounts,
}

impl Change {
    /// Creates the change that `splice` makes on `side`.
    fn new(found: &FoundDifferences, side: ComparedSide, splice: &LineSplice) -> Self {
        let first = found.differences.partition_point(|stretch| stretch.lines(side).end < splice.lines.start);
        let next = found.differences.partition_point(|stretch| stretch.lines(side).start <= splice.lines.end).max(first);
        let touched = found.differences.get(first..next).unwrap_or_default();
        let start = touched.first().filter(|stretch| stretch.lines(side).start <= splice.lines.start).cloned();
        let start = start.unwrap_or_else(|| equal_place(found, first, side, splice.lines.start));
        let end = touched.last().filter(|stretch| stretch.lines(side).end >= splice.lines.end).cloned();
        let end = end.unwrap_or_else(|| equal_place(found, next, side, splice.lines.end));
        let compared = Stretch { left: start.left.start..end.left.end, right: start.right.start..end.right.end, rows: start.rows.start..end.rows.end };
        let counts = LineCounts { removed: splice.lines.len(), added: splice.added_count };
        let (left, right) = match side {
            ComparedSide::Left => (counts, LineCounts::default()),
            ComparedSide::Right => (LineCounts::default(), counts),
        };
        Self { compared, differences: first..next, left, right }
    }
}

/// Returns the empty stretch before `line` on `side`, which is among equal lines, above the difference number `next`.
fn equal_place(found: &FoundDifferences, next: usize, side: ComparedSide, line: usize) -> Stretch {
    let before = next.checked_sub(1).and_then(|index| found.differences.get(index)).cloned().unwrap_or_default();
    let distance = line - before.lines(side).end;
    let place = |end: usize| end + distance..end + distance;
    Stretch { left: place(before.left.end), right: place(before.right.end), rows: place(before.rows.end) }
}

/// Returns `changes`, which are in order, with those joined that have no equal row between them.
fn joined(changes: Vec<Change>) -> Vec<Change> {
    let mut result: Vec<Change> = Vec::with_capacity(changes.len());
    for change in changes {
        match result.last_mut().filter(|last| change.compared.rows.start <= last.compared.rows.end) {
            Some(last) => {
                last.compared.left.end = last.compared.left.end.max(change.compared.left.end);
                last.compared.right.end = last.compared.right.end.max(change.compared.right.end);
                last.compared.rows.end = last.compared.rows.end.max(change.compared.rows.end);
                last.differences.end = last.differences.end.max(change.differences.end);
                (last.left, last.right) = (last.left.and(change.left), last.right.and(change.right));
            }
            None => result.push(change),
        }
    }
    result
}

/// Returns `range` moved as far as `from` is from `to`. It does not start before `from`.
const fn moved(range: &Range<usize>, from: usize, to: usize) -> Range<usize> {
    range.start - from + to..range.end - from + to
}
