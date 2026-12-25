//! The [`CellTone`] type.

use rustide_theme::{ThemeColor, ThemeColors};

/// The color of the text of a [`crate::ListCell`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CellTone {
    /// The color of the row's text.
    #[default]
    Usual,
    /// Faded, for what counts less, such as a test that has not run. In a selected row it is drawn like the row's other text.
    Faded,
    /// The color of a warning, such as that of the duration of a slow test.
    Warning,
    /// The color of a value that has changed since it was shown last, as while a program is debugged (VARIABLES-006).
    Changed,
    /// The color of a link, such as the one below a selected event (DIAGTOOLS-072).
    Link,
    /// The color of a number that has grown, such as that of the objects of a type between two snapshots (DIAGTOOLS-082).
    Grown,
    /// The color of a number that has shrunk.
    Shrunk,
}

impl CellTone {
    /// Returns the color of a text with this tone in a row that is selected or not, or `None` for the color of the row's text.
    pub(crate) const fn color(self, is_row_selected: bool, colors: &ThemeColors) -> Option<ThemeColor> {
        match (self, is_row_selected) {
            (Self::Usual, _) | (Self::Faded, true) => None,
            (Self::Faded, false) => Some(colors.list_faded_text),
            (Self::Warning, _) => Some(colors.list_warning_text),
            (Self::Changed, _) => Some(colors.changed_value_text),
            (Self::Link, _) => Some(colors.link_text),
            (Self::Grown, _) => Some(colors.change_mark_deleted),
            (Self::Shrunk, _) => Some(colors.change_mark_added),
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/cell_tone.rs"]
mod tests;
