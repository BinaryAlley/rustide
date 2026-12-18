//! The [`ProjectNumber`] type.

use std::fmt;

/// The number of a project in one build. The host counts from 1, in the order in which projects start or are found to need no building.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct ProjectNumber(u32);

impl ProjectNumber {
    /// Creates the number `value`.
    pub const fn new(value: u32) -> Self {
        Self(value)
    }

    /// Returns the number as an integer.
    pub const fn get(self) -> u32 {
        self.0
    }
}

impl fmt::Display for ProjectNumber {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

#[cfg(test)]
#[path = "../tests/unit/project_number.rs"]
mod tests;
