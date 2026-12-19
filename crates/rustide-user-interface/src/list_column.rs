//! The [`ListColumn`] and [`ColumnWidth`] types.

use rustide_theme::LogicalPixels;

/// A column of a [`crate::ColumnList`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ListColumn {
    /// What names it in the list's state, such as `description`.
    pub id: &'static str,
    /// What stands over it. It may be empty.
    pub heading: &'static str,
    /// How wide it is.
    pub width: ColumnWidth,
    /// Whether resting the pointer on a text that is cut off in this column shows all of it ([`crate::ColumnListContent::full_text`]).
    pub has_tooltip: bool,
}

/// How wide a column is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ColumnWidth {
    /// As wide as this.
    Fixed(LogicalPixels),
    /// What the other columns leave.
    Rest,
}
