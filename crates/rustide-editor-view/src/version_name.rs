//! The [`VersionName`] type.

use gpui::SharedString;

/// What a version of a file is called in a comparison: above its text (COMPARE-012), and for programs, which read it in the state (COMPARE-101).
///
/// A plain text is both names at once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionName {
    /// What stands above the text, such as "Staged".
    shown: SharedString,
    /// What the state calls the version, such as "staged".
    in_state: SharedString,
    /// Whether the reader has to be told that this version is at the left, also where one editor shows both texts.
    is_told_at_left: bool,
}

impl VersionName {
    /// Creates the name `shown` of a version that the state calls `in_state`.
    pub fn new(shown: impl Into<SharedString>, in_state: impl Into<SharedString>) -> Self {
        Self { shown: shown.into(), in_state: in_state.into(), is_told_at_left: false }
    }

    /// Returns the name of a version that nobody expects at the left of a comparison. One editor for both texts names it above them too, which it otherwise
    /// does only for a file that was renamed (COMPARE-012).
    #[must_use]
    pub fn told_at_left(self) -> Self {
        Self { is_told_at_left: true, ..self }
    }

    /// Returns what stands above the text.
    pub const fn shown(&self) -> &SharedString {
        &self.shown
    }

    /// Returns what the state calls the version.
    pub(crate) const fn in_state(&self) -> &SharedString {
        &self.in_state
    }

    /// Returns whether one editor for both texts names the version when it is at the left.
    pub const fn is_told_at_left(&self) -> bool {
        self.is_told_at_left
    }
}

impl<Text: Into<SharedString>> From<Text> for VersionName {
    fn from(text: Text) -> Self {
        let shown = text.into();
        Self { in_state: shown.clone(), shown, is_told_at_left: false }
    }
}

#[cfg(test)]
#[path = "../tests/unit/version_name.rs"]
mod tests;
