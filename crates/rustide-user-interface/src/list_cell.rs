//! The [`ListCell`] type.

use std::ops::Range;

use gpui::SharedString;

use crate::{single_line, single_line::long_line};

/// What a row of a [`crate::ColumnList`] shows in one column.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListCell {
    /// The text, in one line; for an icon its name in words, which only automation reads.
    text: SharedString,
    /// The icon shown instead of the text, if any.
    icon: Option<&'static str>,
    /// The parts of the text that a search found, in bytes.
    matches: Vec<Range<usize>>,
    /// How far the text is indented, as in a tree.
    level: usize,
    /// Whether the text is bold, as that of a row that stands for the rows under it.
    is_bold: bool,
}

impl ListCell {
    /// Creates a cell that shows `text` in one line, cut off at its end when it does not fit.
    pub fn text(text: &str) -> Self {
        Self { text: single_line(text), icon: None, matches: Vec::new(), level: 0, is_bold: false }
    }

    /// Creates a cell that shows `text` in one line to its end, for a list of plain text that scrolls to the side ([`crate::ColumnListLook::Text`]).
    pub fn long_text(text: &str) -> Self {
        Self { text: long_line(text), ..Self::text("") }
    }

    /// Creates a cell that shows the icon `icon`, which automation reads as `meaning`.
    pub fn icon(icon: &'static str, meaning: &'static str) -> Self {
        Self { icon: Some(icon), ..Self::text(meaning) }
    }

    /// Returns the cell with the parts `matches` of its text filled as what a search found, in their order. What lies behind the end of the text is left out.
    #[must_use]
    pub fn with_matches(mut self, matches: impl IntoIterator<Item = Range<usize>>) -> Self {
        let is_in_text = |found: &Range<usize>| !found.is_empty() && self.text.get(found.clone()).is_some();
        self.matches = matches.into_iter().filter(is_in_text).collect();
        self
    }

    /// Returns the cell with its text indented by `level` steps.
    #[must_use]
    pub const fn at_level(mut self, level: usize) -> Self {
        self.level = level;
        self
    }

    /// Returns the cell with a bold text.
    #[must_use]
    pub const fn bold(mut self) -> Self {
        self.is_bold = true;
        self
    }

    /// Returns the text, or what the icon means.
    pub(crate) const fn shown_text(&self) -> &SharedString {
        &self.text
    }

    /// Returns the parts of the text that a search found.
    pub(crate) fn matches(&self) -> &[Range<usize>] {
        &self.matches
    }

    /// Returns the cell with only the bytes `part` of its text, and with what of the matches is in them.
    pub(crate) fn part(&self, part: Range<usize>) -> Self {
        let in_part = |offset: usize| offset.clamp(part.start, part.end).saturating_sub(part.start);
        let matches = self.matches.iter().map(|found| in_part(found.start)..in_part(found.end));
        Self { text: SharedString::from(self.text.get(part.clone()).unwrap_or_default().to_owned()), ..self.clone() }.with_matches(matches)
    }

    /// Returns how far the text is indented.
    pub(crate) const fn level(&self) -> usize {
        self.level
    }

    /// Returns whether the text is bold.
    pub(crate) const fn is_bold(&self) -> bool {
        self.is_bold
    }

    /// Returns the name of the icon shown instead of the text.
    pub(crate) const fn shown_icon(&self) -> Option<&'static str> {
        self.icon
    }
}

#[cfg(test)]
#[path = "../tests/unit/list_cell.rs"]
mod tests;
