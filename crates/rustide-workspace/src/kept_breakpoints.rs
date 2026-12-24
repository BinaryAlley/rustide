//! The [`KeptBreakpoints`] type.

use crate::{Breakpoint, BreakpointGroups};

/// The breakpoints of a solution with the groups that they are in, as a file keeps them (BREAKPOINT-017, BREAKPOINT-071).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct KeptBreakpoints {
    /// The breakpoints.
    pub breakpoints: Vec<Breakpoint>,
    /// The groups, also those that no breakpoint is in. Each group of a breakpoint is one of them.
    pub groups: BreakpointGroups,
}

impl KeptBreakpoints {
    /// Returns whether there is nothing to keep.
    pub fn is_empty(&self) -> bool {
        self.breakpoints.is_empty() && self.groups.is_empty()
    }
}
