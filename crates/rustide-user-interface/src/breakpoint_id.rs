//! The [`BreakpointId`] type.

use std::fmt;

/// What tells a breakpoint from every other one while Rustide runs, wherever its text moves. It is not kept over a restart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct BreakpointId(u64);

impl BreakpointId {
    /// Creates the identifier with the number `number`.
    pub(crate) const fn new(number: u64) -> Self {
        Self(number)
    }
}

impl fmt::Display for BreakpointId {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.fmt(formatter)
    }
}
