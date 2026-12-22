//! The [`DebuggedThreadId`] type.

use std::fmt;

/// The identifier the debugger gives a thread of the debugged program.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Serialize, serde::Deserialize)]
#[serde(transparent)]
pub struct DebuggedThreadId(i64);

impl DebuggedThreadId {
    /// Creates the identifier with the number `id`, as the debugger reported it.
    pub const fn new(id: i64) -> Self {
        Self(id)
    }

    /// Returns the number the debugger knows the thread by.
    pub const fn get(self) -> i64 {
        self.0
    }
}

impl fmt::Display for DebuggedThreadId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}", self.0)
    }
}

#[cfg(test)]
#[path = "../tests/unit/debugged_thread_id.rs"]
mod tests;
