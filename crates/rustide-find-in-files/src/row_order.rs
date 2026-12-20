//! The [`RowOrder`] type.

use rustide_user_interface::ColumnSorting;

use crate::grouping::Grouping;

/// How the rows of the results are put together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct RowOrder {
    /// The groups that the results stand in.
    pub(crate) grouping: Grouping,
    /// The column that the results are sorted by inside of each group (FINDFILES-090).
    pub(crate) sorting: Option<ColumnSorting>,
    /// Whether the rows are lines of plain text, below one that repeats the search (FINDFILES-036, FINDFILES-088).
    pub(crate) is_text: bool,
}

impl RowOrder {
    /// The order of List View, which has no groups.
    pub(crate) const TEXT: Self = Self { grouping: Grouping::NONE, sorting: None, is_text: true };

    /// Returns the order of the table in the groups of `grouping`.
    pub(crate) const fn table(grouping: Grouping) -> Self {
        Self { grouping, sorting: None, is_text: false }
    }

    /// Returns the same order with the results of each group sorted by `sorting`.
    pub(crate) const fn sorted_by(self, sorting: Option<ColumnSorting>) -> Self {
        Self { sorting, ..self }
    }

    /// Returns whether the results stand as the search went through them, so that those that come later have their rows behind all others.
    pub(crate) fn is_of_the_search(self) -> bool {
        self.sorting.is_none() && self.grouping.is_in_search_order()
    }
}
