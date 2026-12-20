//! The [`RowOrder`] type.

use crate::grouping::Grouping;

/// How the rows of the results are put together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct RowOrder {
    /// The groups that the results stand in.
    pub(crate) grouping: Grouping,
    /// Whether the rows are lines of plain text, below one that repeats the search (FINDFILES-036, FINDFILES-088).
    pub(crate) is_text: bool,
}

impl RowOrder {
    /// The order of List View, which has no groups.
    pub(crate) const TEXT: Self = Self { grouping: Grouping::NONE, is_text: true };

    /// Returns the order of the table in the groups of `grouping`.
    pub(crate) const fn table(grouping: Grouping) -> Self {
        Self { grouping, is_text: false }
    }

    /// Returns whether the results stand as the search went through them, so that those that come later have their rows behind all others.
    pub(crate) fn is_of_the_search(self) -> bool {
        self.grouping.is_in_search_order()
    }
}
