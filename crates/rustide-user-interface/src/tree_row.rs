//! The [`TreeRow`] type.

use std::ops::Range;

use gpui::SharedString;
use rustide_text::ByteOffset;

use crate::TreeRowButton;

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
    /// The letter at the right end of the row, if it has one (GITCHANGES-048).
    pub letter: Option<SharedString>,
    /// The buttons at the right end of the row, left to right, which it shows while the pointer is on it or it is selected with the keyboard focus
    /// (GITCHANGES-052).
    pub buttons: Vec<TreeRowButton>,
    /// Whether the text is drawn dimmer (GITCHANGES-048).
    pub is_dimmed: bool,
    /// Whether a line is drawn through the text, which is drawn dimmer too (GITCHANGES-048).
    pub is_struck_through: bool,
    /// The tooltip shown below the row while the pointer rests on it (GITCHANGES-051).
    pub tooltip: Option<SharedString>,
}

impl TreeRow {
    /// Creates a row at `depth` with `text` and the icon called `icon`, without a chevron, letter, buttons, tooltip or special text look.
    pub fn new(depth: usize, text: impl Into<SharedString>, icon: &'static str) -> Self {
        Self {
            depth,
            text: text.into(),
            icon,
            expansion: RowExpansion::None,
            is_bold: false,
            highlights: Vec::new(),
            letter: None,
            buttons: Vec::new(),
            is_dimmed: false,
            is_struck_through: false,
            tooltip: None,
        }
    }

    /// Returns the row showing `letter` at its right end (GITCHANGES-048).
    #[must_use]
    pub fn with_letter(mut self, letter: impl Into<SharedString>) -> Self {
        self.letter = Some(letter.into());
        self
    }

    /// Returns the row with `buttons` at its right end, left to right (GITCHANGES-052).
    #[must_use]
    pub fn with_buttons(mut self, buttons: Vec<TreeRowButton>) -> Self {
        self.buttons = buttons;
        self
    }

    /// Returns the row with a line through its text, which is drawn dimmer too (GITCHANGES-048).
    #[must_use]
    pub const fn with_struck_through_text(mut self) -> Self {
        self.is_struck_through = true;
        self
    }

    /// Returns the row with its text drawn dimmer (GITCHANGES-048).
    #[must_use]
    pub const fn with_dimmed_text(mut self) -> Self {
        self.is_dimmed = true;
        self
    }

    /// Returns the row with `tooltip` shown below it while the pointer rests on it (GITCHANGES-051).
    #[must_use]
    pub fn with_tooltip(mut self, tooltip: impl Into<SharedString>) -> Self {
        self.tooltip = Some(tooltip.into());
        self
    }
}
