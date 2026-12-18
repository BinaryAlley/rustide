//! The [`ErrorListEntryId`] type.

use std::fmt;

/// Identifies an entry of an Error List for as long as Rustide runs. The id of an entry that is gone is never given to another (ERRORLIST-061).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ErrorListEntryId(u64);

impl ErrorListEntryId {
    /// Creates the id with the number `number`.
    pub const fn new(number: u64) -> Self {
        Self(number)
    }

    /// Returns the id's number.
    pub const fn get(self) -> u64 {
        self.0
    }
}

impl fmt::Display for ErrorListEntryId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}
