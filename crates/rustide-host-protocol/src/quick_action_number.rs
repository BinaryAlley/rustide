//! The [`QuickActionNumber`] type.

use std::fmt;

/// Identifies a quick action within its list (QUICKACT-023).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct QuickActionNumber(u32);

impl QuickActionNumber {
    /// Creates the number `value`.
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    /// Returns the number.
    pub const fn get(self) -> u32 {
        self.0
    }
}

impl fmt::Display for QuickActionNumber {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

#[cfg(test)]
#[path = "../tests/unit/quick_action_number.rs"]
mod tests;
