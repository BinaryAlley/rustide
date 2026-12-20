//! The [`ToolWindowId`] type.

use std::fmt;

/// The stable identifier of a tool window, such as `solution-explorer`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ToolWindowId(&'static str);

impl ToolWindowId {
    /// Creates an identifier from its text.
    pub const fn new(id: &'static str) -> Self {
        Self(id)
    }

    /// Creates an identifier from its text in a file. The text stays in memory until Rustide ends, like that of every other identifier, so this is only for
    /// what is read once.
    pub(crate) fn from_stored(id: String) -> Self {
        Self(id.leak())
    }

    /// Returns the text of the identifier.
    pub const fn as_str(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for ToolWindowId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.0)
    }
}
