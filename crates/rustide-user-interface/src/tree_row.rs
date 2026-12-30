//! The [`TreeRow`] type.

use std::ops::Range;

use gpui::SharedString;
use rustide_text::ByteOffset;

use crate::{TreeRowButton, TreeStatus};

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

impl RowExpansion {
    /// Returns the name of the icon that a row shows for it, in a tree and in a list with groups alike, or `None` for a row without one.
    pub(crate) const fn icon_name(self) -> Option<&'static str> {
        match self {
            Self::None => None,
            Self::Collapsed => Some("chevron-collapsed"),
            Self::Expanded => Some("chevron-expanded"),
        }
    }
}

/// Whether a tree row shows its buttons only while the pointer is over it or it is selected with the keyboard focus, or always (GITHISTORY-015).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RowButtonReveal {
    /// While the pointer is over the row or the row is selected with the keyboard focus.
    OnPointerOrSelection,
    /// Always.
    Always,
}

/// What the check box of a tree row shows (QUICKACT-011).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TreeRowCheck {
    /// The row and everything below it is ticked.
    Ticked,
    /// Nothing of the row is ticked.
    Unticked,
    /// Only some of what is below the row is ticked.
    Partly,
}

/// One visible row of a [`crate::TreeView`].
#[derive(Debug, Clone, PartialEq, Eq)]
#[expect(clippy::struct_excessive_bools, reason = "each flag is an independent part of the look")]
pub struct TreeRow {
    /// How deep the row is; the root is 0.
    pub depth: usize,
    /// The text.
    pub text: SharedString,
    /// The icon's name. The place of the icon stays empty in a row without one.
    pub icon: Option<&'static str>,
    /// The name of an icon drawn over that one, as large as it and see-through where it has nothing, such as the arrow of a linked file (SETREE-043).
    pub icon_overlay: Option<&'static str>,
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
    /// Whether the row stands for something that was cut, so that its icon and its status glyph are drawn half see-through (FILEOP-121).
    pub is_cut: bool,
    /// The tooltip shown below the row while the pointer rests on it (GITCHANGES-051).
    pub tooltip: Option<SharedString>,
    /// Where in the text the dimmer part starts, when only the end is drawn dimmer, such as the kind of a conflict
    /// (GITCONFLICT-011).
    pub dimmed_suffix_start: Option<ByteOffset>,
    /// The status whose glyph stands in the status slot, if the row has one (GITLINK-020).
    pub status: Option<TreeStatus>,
    /// A second text that stands after the first at a fixed distance, in dimmer text, as the Path column of the list view does (GITCHANGES-081).
    pub second_text: Option<SharedString>,
    /// A glyph shown at the right end of the row before its letter and buttons, always, such as the outgoing and incoming glyph of the current branch
    /// (GITHISTORY-012).
    pub trailing_icon: Option<&'static str>,
    /// Whether the row shows its buttons also while the pointer is elsewhere and the row is not selected (GITHISTORY-015).
    pub button_reveal: RowButtonReveal,
    /// What the check box before the icon shows, or `None` for a row without one (QUICKACT-011).
    pub check: Option<TreeRowCheck>,
    /// How the row stands out in a tree in which several rows can be selected ([`crate::TreeView::with_several_selected`]), or `None` for a row that does not,
    /// or only as the one that the tree has as its selected row (FILEOP-140).
    pub mark: Option<TreeRowMark>,
}

/// How a row stands out while several rows of its tree are selected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TreeRowMark {
    /// It is one of the selected rows.
    Selected,
    /// It is not selected, and the keys go on from it.
    KeyboardPlace,
}

impl TreeRow {
    /// Creates a row at `depth` with `text` and the icon called `icon`, if it has one, without a chevron, letter, buttons, tooltip, status or special text
    /// look.
    pub fn new(depth: usize, text: impl Into<SharedString>, icon: impl Into<Option<&'static str>>) -> Self {
        Self {
            depth,
            text: text.into(),
            icon: icon.into(),
            icon_overlay: None,
            expansion: RowExpansion::None,
            is_bold: false,
            highlights: Vec::new(),
            letter: None,
            buttons: Vec::new(),
            is_dimmed: false,
            is_struck_through: false,
            is_cut: false,
            tooltip: None,
            dimmed_suffix_start: None,
            status: None,
            second_text: None,
            trailing_icon: None,
            button_reveal: RowButtonReveal::OnPointerOrSelection,
            check: None,
            mark: None,
        }
    }

    /// Returns the row with a check box before its icon that shows `check` (QUICKACT-011).
    #[must_use]
    pub const fn with_check(mut self, check: TreeRowCheck) -> Self {
        self.check = Some(check);
        self
    }

    /// Returns the row with `icon` at the right end, before its letter and buttons (GITHISTORY-012).
    #[must_use]
    pub const fn with_trailing_icon(mut self, icon: &'static str) -> Self {
        self.trailing_icon = Some(icon);
        self
    }

    /// Returns the row showing its buttons always, also while the pointer is elsewhere and the row is not selected (GITHISTORY-015).
    #[must_use]
    pub const fn with_buttons_always_shown(mut self) -> Self {
        self.button_reveal = RowButtonReveal::Always;
        self
    }

    /// Returns the row with the status glyph of `status` in its status slot (GITLINK-020).
    #[must_use]
    pub const fn with_status(mut self, status: TreeStatus) -> Self {
        self.status = Some(status);
        self
    }

    /// Returns the row with `text` as a second column after its first text, drawn dimmer (GITCHANGES-081).
    #[must_use]
    pub fn with_second_text(mut self, text: impl Into<SharedString>) -> Self {
        self.second_text = Some(text.into());
        self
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

    /// Returns the row with `suffix` appended to its text and drawn dimmer (GITCONFLICT-011).
    #[must_use]
    pub fn with_dimmed_suffix(mut self, suffix: impl AsRef<str>) -> Self {
        let start = self.text.len();
        let suffix = suffix.as_ref();
        if !suffix.is_empty() {
            let mut text = String::with_capacity(start.saturating_add(suffix.len()));
            text.push_str(&self.text);
            text.push_str(suffix);
            self.text = text.into();
            self.dimmed_suffix_start = Some(ByteOffset::new(start));
        }
        self
    }
}

#[cfg(test)]
#[path = "../tests/unit/tree_row.rs"]
mod tests;
