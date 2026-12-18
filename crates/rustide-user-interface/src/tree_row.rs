//! The [`TreeRow`] type.

use std::ops::Range;

use gpui::SharedString;
use rustide_text::ByteOffset;

/// Whether a tree row can be expanded, and whether it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RowExpansion {
    /// The row has no children, or shows no chevron.
    None,
    /// The row has children that are hidden.
    Collapsed,
    /// The row's children are shown below it.
    Expanded,
}

/// One visible row of a [`crate::TreeView`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TreeRow {
    /// How deep the row is; the root is 0.
    pub depth: usize,
    /// The text.
    pub text: SharedString,
    /// The icon's name.
    pub icon: &'static str,
    /// Whether the row can be expanded, and whether it is.
    pub expansion: RowExpansion,
    /// Whether the text is bold.
    pub is_bold: bool,
    /// The parts of the text that a search found, in order, which have a fill behind them (SESEARCH-043).
    pub highlights: Vec<Range<ByteOffset>>,
}
