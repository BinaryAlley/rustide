//! The [`BreakpointLine`] type.

/// A breakpoint of a source file, as the debugger is told it: the line it is on, counted from one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BreakpointLine {
    /// The line.
    pub line: u32,
}

#[cfg(test)]
#[path = "../tests/unit/breakpoint_line.rs"]
mod tests;
