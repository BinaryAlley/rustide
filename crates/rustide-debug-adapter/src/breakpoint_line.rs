//! The [`BreakpointLine`] type.

/// A breakpoint of a source file, as the debugger is told it: the line it is on, counted from one.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BreakpointLine {
    /// The line.
    pub line: u32,
    /// The expression that has to be true for the program to pause there, which the debugger evaluates itself; `None` to pause each time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub condition: Option<String>,
}

#[cfg(test)]
#[path = "../tests/unit/breakpoint_line.rs"]
mod tests;
