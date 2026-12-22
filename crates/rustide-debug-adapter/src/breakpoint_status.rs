//! The [`BreakpointStatus`] type.

use crate::{AdapterBreakpointId, SourceFile};

/// What the debugger says about a breakpoint that it was told.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct BreakpointStatus {
    /// The debugger's identifier of the breakpoint.
    pub id: AdapterBreakpointId,
    /// The line the breakpoint is at, counted from one. It differs from the line that was told when that one has no code.
    pub line: u32,
    /// Whether code of the program belongs to the breakpoint, so that the program pauses there.
    #[serde(rename = "verified")]
    pub is_bound: bool,
    /// Why it is not bound, in the debugger's words.
    #[serde(default)]
    pub message: Option<String>,
    /// The line the statement of the breakpoint ends in, once it is bound.
    #[serde(default)]
    pub end_line: Option<u32>,
    /// The file the breakpoint is in, once it is bound.
    #[serde(default)]
    pub source: Option<SourceFile>,
}

#[cfg(test)]
#[path = "../tests/unit/breakpoint_status.rs"]
mod tests;
