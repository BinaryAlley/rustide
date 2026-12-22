//! The [`DebugSessionState`] type.

use rustide_debug_adapter::{DebuggedThreadId, PauseReason};

use crate::DebugSessionEnd;

/// In which state a debugging session is (DEBUGRUN-001, DEBUGRUN-076). It says that the program runs or is paused only once the debugger has said so.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DebugSessionState {
    /// The debugger is being started, or was handed the program and has not said yet that it runs. [`crate::DebugSession::has_begun`] tells the two
    /// apart.
    Starting,
    /// The program runs.
    Running,
    /// The program stands still, and its state can be looked at.
    Paused {
        /// Why it paused.
        reason: PauseReason,
        /// The thread that paused, when the debugger told one.
        thread_id: Option<DebuggedThreadId>,
        /// What the debugger says about the pause beyond its reason, such as the kind of an exception.
        text: Option<String>,
    },
    /// The session is over.
    Ended(DebugSessionEnd),
}

impl DebugSessionState {
    /// Returns what the state is called where a command says why it cannot run, and in the state that agents read: an ended session is `stopped`, as
    /// no session is (DEBUGRUN-076).
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Starting => "starting",
            Self::Running => "running",
            Self::Paused { .. } => "paused",
            Self::Ended(_) => "stopped",
        }
    }
}

#[cfg(test)]
#[path = "../tests/unit/debug_session_state.rs"]
mod tests;
