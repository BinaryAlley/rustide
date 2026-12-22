//! The [`BreakpointBinding`] type.

/// What the debugger of a session says about a breakpoint (BREAKPOINT-013).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BreakpointBinding {
    /// The debugger has not said anything yet: it was not told the breakpoint yet, or has not answered.
    Unknown,
    /// Code of the program belongs to the breakpoint, so the program pauses there.
    Bound {
        /// The line the debugger put the breakpoint at, counted from one. It differs from the line that was set when that one has no code.
        line: u32,
    },
    /// No code of the program belongs to the breakpoint.
    NotBound {
        /// Why, in the debugger's words where it gave any.
        reason: String,
    },
}
