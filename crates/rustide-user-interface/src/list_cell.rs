//! The [`ListCell`] type.

use gpui::SharedString;

use crate::single_line;

/// What a row of a [`crate::ColumnList`] shows in one column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListCell {
    /// The text, in one line; for an icon its name in words, which only automation reads.
    text: SharedString,
    /// The icon shown instead of the text, if any.
    icon: Option<&'static str>,
}

impl ListCell {
    /// Creates a cell that shows `text` in one line, cut off at its end when it does not fit.
    pub fn text(text: &str) -> Self {
        Self { text: single_line(text), icon: None }
    }

    /// Creates a cell that shows the icon `icon`, which automation reads as `meaning`.
    pub fn icon(icon: &'static str, meaning: &'static str) -> Self {
        Self { text: SharedString::from(meaning), icon: Some(icon) }
    }

    /// Returns the text, or what the icon means.
    pub(crate) const fn shown_text(&self) -> &SharedString {
        &self.text
    }

    /// Returns the name of the icon shown instead of the text.
    pub(crate) const fn shown_icon(&self) -> Option<&'static str> {
        self.icon
    }
}
