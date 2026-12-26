//! The [`EqualFold`] type.

/// How many equal lines stay beside a difference (COMPARE-055).
const LINES_BESIDE_DIFFERENCE: usize = 3;

/// Which lines of a stretch of equal ones the summary of a comparison folds to one row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EqualFold {
    /// How many lines stay above the folded ones.
    pub(crate) lead: usize,
    /// How many are folded: none, or at least two, because a single line takes no more room than the row for it.
    pub(crate) count: usize,
}

impl EqualFold {
    /// Returns what is folded in the stretch of `line_count` equal lines that has the number `index` among those around `difference_count` differences.
    pub(crate) const fn new(line_count: usize, index: usize, difference_count: usize) -> Self {
        let lead = if index > 0 { LINES_BESIDE_DIFFERENCE } else { 0 };
        let trail = if index < difference_count { LINES_BESIDE_DIFFERENCE } else { 0 };
        let count = line_count.saturating_sub(lead + trail);
        Self { lead, count: if count > 1 { count } else { 0 } }
    }

    /// Returns how many rows fewer there are because of it.
    pub(crate) const fn saved(self) -> usize {
        self.count.saturating_sub(1)
    }
}
