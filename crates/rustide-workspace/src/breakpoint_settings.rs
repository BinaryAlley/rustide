//! The [`BreakpointSettings`] and [`BreakpointAction`] types.

use std::collections::BTreeSet;

use crate::{BreakpointExpression, BreakpointId, BreakpointMessage, HitCondition};

/// What the user can say of a breakpoint besides its place and whether it is on (BREAKPOINT-080). The default is a plain breakpoint, at which the program
/// pauses each time.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct BreakpointSettings {
    /// The expression that has to hold for the breakpoint to be hit.
    pub expression: Option<BreakpointExpression>,
    /// The condition on the number of its hits.
    pub hit_condition: Option<HitCondition>,
    /// What it does when it takes effect, in place of only pausing the program.
    pub action: Option<BreakpointAction>,
    /// Whether it is switched off when it has taken effect (BREAKPOINT-085).
    pub is_disabled_once_hit: bool,
    /// The breakpoint that has to take effect before this one does anything (BREAKPOINT-086).
    pub waits_for: Option<BreakpointId>,
}

/// What a breakpoint does when it takes effect.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BreakpointAction {
    /// What it writes to the output.
    pub message: BreakpointMessage,
    /// Whether the program goes on after that, instead of pausing.
    pub should_go_on: bool,
}

impl BreakpointSettings {
    /// Returns whether they make the program run code of its own during a session: an expression does, and a message can (BREAKPOINT-052).
    pub const fn runs_code(&self) -> bool {
        self.expression.is_some() || self.action.is_some()
    }
}

/// Returns whether the breakpoint `id` would wait for itself, through others or not, if it waited for `awaited` (BREAKPOINT-086). `awaited_by` returns what a
/// breakpoint waits for.
pub fn would_wait_for_itself(id: BreakpointId, awaited: BreakpointId, awaited_by: impl Fn(BreakpointId) -> Option<BreakpointId>) -> bool {
    let mut seen = BTreeSet::new();
    let mut next = Some(awaited);
    while let Some(current) = next {
        if current == id {
            return true;
        }
        // Others can wait in a circle that this one is not in, when a file says so.
        next = if seen.insert(current) { awaited_by(current) } else { None };
    }
    false
}

#[cfg(test)]
#[path = "../tests/unit/breakpoint_settings.rs"]
mod tests;
