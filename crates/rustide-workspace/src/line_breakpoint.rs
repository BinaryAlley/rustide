//! The [`LineBreakpoint`] type.

use crate::{BreakpointId, BreakpointSettings};

/// A breakpoint of the user that is on, as a debugging session is told it: the line that it has in the debugged program, and what the user said of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LineBreakpoint {
    /// What tells it from the others, by which the session counts its hits.
    pub id: BreakpointId,
    /// The line, counted from one.
    pub line: u32,
    /// Its conditions, its message and the rest.
    pub settings: BreakpointSettings,
}
