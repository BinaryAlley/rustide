//! The [`AgentAccess`] type.

use crate::PermissionNeed;

/// Whether AI agents may run a command (AGENTS.md rule 63, ADR 0006). It never limits people.
///
/// A command is dangerous when what it does cannot be undone, can cause harm or asks the user before it goes on, and when in doubt. The feature that registers
/// it says so here, for a command that does nothing yet as well, and never checks by itself: automation does, before anything else.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AgentAccess {
    /// Agents may always run the command.
    Harmless,
    /// Agents may run the command only while every permission that applies to its arguments is on.
    NeedsPermissions(&'static [PermissionNeed]),
    /// Agents may never run the command, and no permission changes that.
    UserOnly {
        /// Why, in a sentence that agents read.
        reason: &'static str,
    },
}
