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
    /// What an agent needs depends on more than the command's arguments, such as on the question that is open. A check that the feature sets next to the
    /// command's handler says it each time an agent asks to run the command; while there is no such check, agents are refused.
    DependsOnState {
        /// What it depends on, in a sentence that agents read.
        explanation: &'static str,
    },
    /// Agents may never run the command, and no permission changes that.
    UserOnly {
        /// Why, in a sentence that agents read.
        reason: &'static str,
    },
}

impl AgentAccess {
    /// The access of a command that does nothing yet and whose danger is not decided, because no spec says what it will do: the user alone may run it until
    /// it is decided (MCPOPTIONS-064).
    pub const UNDECIDED: Self =
        Self::UserOnly { reason: "Only the user can run this command, because what it may do for AI agents is not decided yet." };
}
