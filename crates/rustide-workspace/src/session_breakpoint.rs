//! The [`SessionBreakpoint`] type.

use crate::BreakpointBinding;

/// A breakpoint as a debugging session knows it: where it was set, and what the debugger says about it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionBreakpoint {
    /// The line the breakpoint was set on, counted from one.
    pub line: u32,
    /// What the debugger says about it.
    pub binding: BreakpointBinding,
}
