//! The [`ShownRows`] and [`RowLook`] types.

use std::collections::BTreeSet;

use gpui::Task;

use crate::list_row::ListRow;

/// What the rows of a list follow besides what the client listed. Rows that were made for another look than the current one are out of date.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct RowLook {
    /// The names of the groups that are closed (CONTAINERS-025).
    pub(crate) closed: BTreeSet<String>,
    /// Whether containers are grouped by their Compose project (CONTAINERS-090). Nothing for images.
    pub(crate) is_grouped: bool,
    /// How a container is named (CONTAINERS-091). Nothing for images.
    pub(crate) format: String,
}

/// The rows that one of the two lists shows, which are made in the background (CONTAINERS-015).
#[derive(Debug, Default)]
pub(crate) struct ShownRows {
    /// The rows, top down.
    pub(crate) rows: Vec<ListRow>,
    /// The look of the rows, or of those that are being made in their place.
    pub(crate) look: RowLook,
    /// What makes the rows that take the place of these, while it does. Dropping it gives those up.
    pub(crate) making: Option<Task<()>>,
}
