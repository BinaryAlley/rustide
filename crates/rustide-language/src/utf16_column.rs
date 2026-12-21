//! The [`Utf16Column`] type.

/// A column inside a line, counted in UTF-16 code units from the line's start, starting at 0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Default)]
pub struct Utf16Column(u32);

impl Utf16Column {
    /// Creates a column `units` UTF-16 code units from the line's start.
    pub const fn new(units: u32) -> Self {
        Self(units)
    }

    /// Returns the number of UTF-16 code units from the line's start.
    pub const fn get(self) -> u32 {
        self.0
    }
}
