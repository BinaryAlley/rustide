//! The [`ComparisonSummary`] type.

use std::{ops::Range, sync::Arc};

use crate::{ComparedSide, ComparisonOrder, FoldedLines, LineIndex, TextComparison};

/// Which equal lines of two compared texts are not shown, so that what differs is seen without them (COMPARE-055).
///
/// Of a stretch of equal lines some stay beside each difference. The others are folded to one row, that of their first line. Which ones these are follows from
/// the comparison, for which everything here is asked, so only what was opened is kept: nothing, at first. Both texts have the same lines folded.
///
/// Every lookup takes a time logarithmic in the number of the differences and of what was opened.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ComparisonSummary {
    /// What was opened: the lines of the left text that were folded, in order. The left text stays as it is while the right one is edited.
    opened_lines: Arc<[Range<usize>]>,
    /// The stretches of equal lines that are open because of it, in order.
    opened: Arc<[OpenedStretches]>,
}

impl ComparisonSummary {
    /// Returns the summary for `comparison`, a later one of the same left text. What was opened stays open, also when differences came or went in it.
    #[must_use]
    pub fn for_comparison(&self, comparison: &TextComparison) -> Self {
        Self::with_opened_lines(Arc::clone(&self.opened_lines), comparison)
    }

    /// Returns the summary with the folded lines shown that `line` of the text on `side` is one of, or `None` when it is not folded.
    pub fn opened_at(&self, comparison: &TextComparison, side: ComparedSide, line: LineIndex) -> Option<Self> {
        let (_, stretch) = self.folded_stretch(comparison, side, line)?;
        let fold = comparison.fold(stretch);
        let start = comparison.equal_start(ComparisonOrder::Lines(ComparedSide::Left), stretch) + fold.lead;
        let lines = start..start + fold.count;
        let mut opened_lines = self.opened_lines.to_vec();
        opened_lines.insert(opened_lines.partition_point(|opened| opened.start < lines.start), lines);
        Some(Self::with_opened_lines(opened_lines.into(), comparison))
    }

    /// Returns the folded lines that `line` of the text on `side` is one of, if it is.
    pub fn folded_at(&self, comparison: &TextComparison, side: ComparedSide, line: LineIndex) -> Option<FoldedLines> {
        self.folded_stretch(comparison, side, line).map(|(folded, _)| folded)
    }

    /// Returns whether the same lines were opened in `other`.
    pub fn has_same_open(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.opened_lines, &other.opened_lines) || self.opened_lines == other.opened_lines
    }

    /// Returns where the place `place` in `order` is among those that are shown. All folded lines are where the first one of them is.
    pub fn shown_place(&self, comparison: &TextComparison, order: ComparisonOrder, place: usize) -> usize {
        let next = comparison.first_difference_below(order, place);
        if next < comparison.difference_count() && comparison.difference_places(order, next).start <= place {
            return place - self.saved_before(comparison, next + 1);
        }
        let fold = comparison.fold(next);
        let distance = place - comparison.equal_start(order, next);
        if self.is_open(next) || distance <= fold.lead {
            place - self.saved_before(comparison, next)
        } else if distance < fold.lead + fold.count {
            place - (distance - fold.lead) - self.saved_before(comparison, next)
        } else {
            place - self.saved_before(comparison, next + 1)
        }
    }

    /// Returns the place in `order` that is number `shown` among those that are shown, the first one of folded lines: the inverse of [`Self::shown_place`].
    pub fn place_shown(&self, comparison: &TextComparison, order: ComparisonOrder, shown: usize) -> usize {
        let next = comparison.first_index_where(|index, _| comparison.difference_places(order, index).end - self.saved_before(comparison, index + 1) > shown);
        let below = shown + self.saved_before(comparison, next + 1);
        if next < comparison.difference_count() && comparison.difference_places(order, next).start <= below {
            return below;
        }
        let above = shown + self.saved_before(comparison, next);
        let is_above = self.is_open(next) || above - comparison.equal_start(order, next) <= comparison.fold(next).lead;
        if is_above { above } else { below }
    }

    /// Creates the summary of `comparison` in which `opened_lines` of the left text, ordered by their starts, are open.
    fn with_opened_lines(opened_lines: Arc<[Range<usize>]>, comparison: &TextComparison) -> Self {
        let left = ComparisonOrder::Lines(ComparedSide::Left);
        let mut opened: Vec<OpenedStretches> = Vec::with_capacity(opened_lines.len());
        for lines in opened_lines.iter() {
            let next = comparison.first_difference_below(left, lines.start);
            let is_in_difference = next < comparison.difference_count() && comparison.difference_places(left, next).start <= lines.start;
            let end = comparison.first_difference_below(left, lines.end.saturating_sub(1)) + 1;
            let start = (next + usize::from(is_in_difference)).max(opened.last().map_or(0, |last| last.stretches.end));
            if start < end {
                let saved = comparison.folded_before(end) - comparison.folded_before(start);
                let saved_through = opened.last().map_or(0, |last| last.saved_through) + saved;
                opened.push(OpenedStretches { stretches: start..end, saved_through });
            }
        }
        Self { opened_lines, opened: opened.into() }
    }

    /// Returns the folded lines of which `line` of the text on `side` is one, with the number of the stretch that they are in.
    fn folded_stretch(&self, comparison: &TextComparison, side: ComparedSide, line: LineIndex) -> Option<(FoldedLines, usize)> {
        let order = ComparisonOrder::Lines(side);
        let stretch = comparison.first_difference_below(order, line.get());
        let fold = comparison.fold(stretch);
        let first = comparison.equal_start(order, stretch) + fold.lead;
        let is_folded = (first..first + fold.count).contains(&line.get()) && !self.is_open(stretch);
        is_folded.then(|| (FoldedLines { first: LineIndex::new(first), count: fold.count }, stretch))
    }

    /// Returns whether the stretch of equal lines above the difference number `index` was opened.
    fn is_open(&self, index: usize) -> bool {
        let next = self.opened.partition_point(|opened| opened.stretches.end <= index);
        self.opened.get(next).is_some_and(|opened| opened.stretches.start <= index)
    }

    /// Returns how many rows fewer there are above the stretch of equal lines number `index` because of what is folded.
    fn saved_before(&self, comparison: &TextComparison, index: usize) -> usize {
        let next = self.opened.partition_point(|opened| opened.stretches.end <= index);
        let shown_above = next.checked_sub(1).and_then(|last| self.opened.get(last)).map_or(0, |opened| opened.saved_through);
        let folded = comparison.folded_before(index);
        let reached = self.opened.get(next).filter(|opened| opened.stretches.start < index);
        folded - shown_above - reached.map_or(0, |opened| folded - comparison.folded_before(opened.stretches.start))
    }
}

/// Neighboring stretches of equal lines that are open, by their numbers. The stretch with the number of a difference is the one above it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct OpenedStretches {
    /// The numbers of the stretches.
    stretches: Range<usize>,
    /// How many rows would be saved if these and those above them were folded.
    saved_through: usize,
}

#[cfg(test)]
#[path = "../tests/unit/comparison_summary.rs"]
mod tests;
