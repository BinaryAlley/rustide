//! The [`AdapterBreakpointId`] type.

/// The identifier the debugger gives a breakpoint that it was told, by which it says later what became of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, serde::Deserialize)]
#[serde(transparent)]
pub struct AdapterBreakpointId(i64);

impl AdapterBreakpointId {
    /// Creates the identifier with the number `id`, as the debugger reported it.
    pub const fn new(id: i64) -> Self {
        Self(id)
    }

    /// Returns the number the debugger knows the breakpoint by.
    pub const fn get(self) -> i64 {
        self.0
    }
}

#[cfg(test)]
#[path = "../tests/unit/adapter_breakpoint_id.rs"]
mod tests;
