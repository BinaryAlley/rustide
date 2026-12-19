//! The [`TabWidth`] type.

use crate::error::TabWidthError;

/// A limit for the width of a document tab (DOCWELL-008), in logical pixels: from the left edge of a tab to that of the next one, so the gap between them
/// counts. It is always in the range that the settings allow, also when it was read from the settings file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "u16", into = "u16")]
pub(crate) struct TabWidth(u16);

impl TabWidth {
    /// How wide a tab may be until the user chooses otherwise.
    pub(crate) const DEFAULT_MAXIMUM: Self = Self(215);
    /// How narrow a tab may be until the user chooses otherwise.
    pub(crate) const DEFAULT_MINIMUM: Self = Self(60);
    /// The largest limit a user can choose.
    const LARGEST: u16 = 500;
    /// The smallest limit a user can choose.
    const SMALLEST: u16 = 40;

    /// Creates the limit of `width` logical pixels.
    ///
    /// # Errors
    ///
    /// Returns [`TabWidthError`] when `width` is less than 40 or more than 500.
    pub(crate) const fn new(width: u16) -> Result<Self, TabWidthError> {
        if width < Self::SMALLEST || width > Self::LARGEST {
            return Err(TabWidthError { width, smallest: Self::SMALLEST, largest: Self::LARGEST });
        }
        Ok(Self(width))
    }

    /// Returns the width, in logical pixels.
    pub(crate) const fn get(self) -> u16 {
        self.0
    }
}

impl TryFrom<u16> for TabWidth {
    type Error = TabWidthError;

    fn try_from(width: u16) -> Result<Self, Self::Error> {
        Self::new(width)
    }
}

impl From<TabWidth> for u16 {
    fn from(width: TabWidth) -> Self {
        width.get()
    }
}

#[cfg(test)]
#[path = "../tests/unit/tab_width.rs"]
mod tests;
