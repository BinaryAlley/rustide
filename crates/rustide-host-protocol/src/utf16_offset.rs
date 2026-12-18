//! The [`Utf16Offset`] type.

use std::fmt;

/// A position in a document's text, counted in UTF-16 code units from its start, as Roslyn counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct Utf16Offset(u32);

impl Utf16Offset {
    /// Creates the offset `units` code units from the start of a text.
    pub const fn new(units: u32) -> Self {
        Self(units)
    }

    /// Returns the number of code units from the start of the text.
    pub const fn get(self) -> u32 {
        self.0
    }
}

impl fmt::Display for Utf16Offset {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

#[cfg(test)]
#[path = "../tests/unit/utf16_offset.rs"]
mod tests;
