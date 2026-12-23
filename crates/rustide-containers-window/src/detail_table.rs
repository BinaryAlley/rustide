//! The [`DetailTable`] type.

use crate::listing::ROW_LIMIT;

/// What stands below a table of which only the first rows are kept (CONTAINERS-114).
const FIRST_ROWS_TEXT: &str = "Rustide shows only the first 10,000 rows.";

/// The rows that a detail tab shows: a table of several columns, or lines of text as rows of one cell. Every text is cleaned (CONTAINERS-113).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DetailTable {
    /// The rows, each with the text of every column, at most [`ROW_LIMIT`] of them (CONTAINERS-114).
    pub(crate) rows: Vec<Vec<String>>,
    /// Whether there were more rows than that.
    pub(crate) has_more: bool,
    /// What stands below the rows when some were left out and no row says so.
    pub(crate) notice: Option<&'static str>,
}

impl DetailTable {
    /// Creates the table of `rows`, of which it keeps the first [`ROW_LIMIT`].
    pub(crate) fn of_first(mut rows: Vec<Vec<String>>) -> Self {
        let has_more = rows.len() > ROW_LIMIT;
        rows.truncate(ROW_LIMIT);
        Self { rows, has_more, notice: has_more.then_some(FIRST_ROWS_TEXT) }
    }

    /// Creates the table of the lines `lines`, of which it keeps the first [`ROW_LIMIT`].
    pub(crate) fn of_lines(lines: Vec<String>) -> Self {
        Self::of_first(lines.into_iter().map(|line| vec![line]).collect())
    }
}
