//! The [`ColumnListPointerEvent`] type.

/// What the pointer does in a list with columns that only some owners want to know, beside the [`crate::ColumnListEvent`]s that all of them handle. Rows are
/// named by their keys.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColumnListPointerEvent<K> {
    /// The user clicked the expander in the row of a group ([`crate::ListCell::with_expansion`]). The click selects nothing, and the owner folds the group. A
    /// list that was asked to tells the arrow of a row of a tree so too ([`crate::ColumnList::with_fold_clicks`]).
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
    /// The user double-clicked a cell, in place of [`crate::ColumnListEvent::Activated`]. Only a list that was asked to tells it
    /// ([`crate::ColumnList::with_opened_cells`]).
    CellOpened {
        /// The row.
        key: K,
        /// The identifier of the column.
        column: &'static str,
    },
    /// The user dragged a row to another place ([`crate::ListRows::can_be_moved`]). The owner moves it.
    RowDropped {
        /// The row.
        key: K,
        /// The row that can be moved and before which it lands, or `None` behind the last one.
        before: Option<K>,
    },
}
