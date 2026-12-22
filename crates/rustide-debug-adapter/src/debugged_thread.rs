//! The [`DebuggedThread`] type.

use crate::DebuggedThreadId;

/// A thread of the debugged program, as the debugger lists it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct DebuggedThread {
    /// The thread's identifier.
    pub id: DebuggedThreadId,
    /// The thread's name, as the debugger shows it.
    pub name: String,
}

#[cfg(test)]
#[path = "../tests/unit/debugged_thread.rs"]
mod tests;
