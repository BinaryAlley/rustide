//! The [`VersionName`] type.

use gpui::SharedString;

/// What a version of a file is called in a comparison: above its text (COMPARE-012), and for programs, which read it in the state (COMPARE-101).
///
/// A plain text is both names at once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionName {
    /// What stands above the text, such as "Index".
    shown: SharedString,
    /// What the state calls the version, such as "staged".
    in_state: SharedString,
}

impl VersionName {
    /// Creates the name `shown` of a version that the state calls `in_state`.
    pub fn new(shown: impl Into<SharedString>, in_state: impl Into<SharedString>) -> Self {
        Self { shown: shown.into(), in_state: in_state.into() }
    }

    /// Returns what stands above the text.
    pub const fn shown(&self) -> &SharedString {
        &self.shown
    }

    /// Returns what the state calls the version.
    pub(crate) const fn in_state(&self) -> &SharedString {
        &self.in_state
    }
}

impl<Text: Into<SharedString>> From<Text> for VersionName {
    fn from(text: Text) -> Self {
        let shown = text.into();
        Self { in_state: shown.clone(), shown }
    }
}

#[cfg(test)]
#[path = "../tests/unit/version_name.rs"]
mod tests;
