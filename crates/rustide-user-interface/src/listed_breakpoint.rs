//! The [`ListedBreakpoint`] type.

use rustide_workspace::Breakpoint;

use crate::BreakpointId;

/// A breakpoint in the list of the [`crate::BreakpointService`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedBreakpoint {
    /// What tells it from the others.
    pub id: BreakpointId,
    /// Where it is now, and what the user has said of it.
    pub breakpoint: Breakpoint,
}
