//! The [`QuickActionListId`] type.

use std::fmt;

/// Identifies a list of quick actions. A host never uses a number twice (QUICKACT-023).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct QuickActionListId(u64);

impl QuickActionListId {
    /// Creates the identifier `value`.
    pub const fn new(value: u64) -> Self {
        Self(value)
    }

    /// Returns the number that identifies the list.
    pub const fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for QuickActionListId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

#[cfg(test)]
#[path = "../tests/unit/quick_action_list_id.rs"]
mod tests;
