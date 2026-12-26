//! The [`DebuggedVariables`] type.

use rustide_debug_adapter::{CallFrameId, DebuggedVariable, VariableScope, VariableSetId};

/// What the debugger answered about the variables of the paused program, as [`crate::DebugService`] tells it to whoever subscribes to the service: also to
/// those who have not asked. It holds for the pause that the program is in, and until the program runs on.
///
/// The values are what a program holds, so nothing tells them to an agent that may not read what a program writes (DEBUGRUN-082, VARIABLES-070).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DebuggedVariables {
    /// The answer to [`crate::DebugService::list_scopes`].
    Scopes {
        /// The frame whose scopes were asked for.
        frame_id: CallFrameId,
        /// The scopes, or why the debugger did not list them, as a sentence.
        scopes: Result<Vec<VariableScope>, String>,
    },
    /// The answer to [`crate::DebugService::list_variables`].
    Members {
        /// The set whose variables were asked for.
        set: VariableSetId,
        /// How many of the first ones were left out.
        first: u32,
        /// The variables, or why the debugger did not list them, as a sentence.
        variables: Result<Vec<DebuggedVariable>, String>,
    },
    /// What was asked was cancelled for a Continue or a step that the debugger then refused, so no answer comes although the program is still in the same
    /// pause. Whoever still wants one asks again (DEBUGRUN-027).
    Cancelled,
    /// An expression was evaluated, which can have changed any value of the program. The program is still in the same pause, so whoever shows values asks for
    /// them again (IMMEDIATE-013).
    Outdated,
}
