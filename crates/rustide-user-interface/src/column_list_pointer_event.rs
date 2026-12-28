//! The [`ColumnListPointerEvent`] type.

/// What the pointer does in a list with columns that only some owners want to know, beside the [`crate::ColumnListEvent`]s that all of them handle. Rows are
/// named by their keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnListPointerEvent<K> {
    /// The user clicked the expander in the row of a group ([`crate::ListCell::with_expansion`]). The click selects nothing, and the owner folds the group.
    ExpanderClicked(K),
    /// The user clicked the text of a cell that is a link ([`crate::ListCell::linked`]). The click selects nothing.
    LinkClicked {
        /// The row.
        key: K,
        /// The identifier of the column.
        column: &'static str,
    },
    /// The user clicked the button at the end of a cell ([`crate::ListCell::with_button`]). The click selects nothing.
    ButtonClicked {
        /// The row.
        key: K,
        /// The identifier of the column.
        column: &'static str,
    },
    /// The user clicked the heading of the column with this id with Shift held, to sort by it behind the columns before. Only a list that was asked to tells it
    /// ([`crate::ColumnList::with_added_sortings`]).
    SortingAdded(&'static str),
    /// The pointer came onto a row, or left the last one with `None`. Only a list that was asked to tells it ([`crate::ColumnList::with_hovered_rows`]).
    RowHovered(Option<K>),
}
