//! The [`DebugSessionEnd`] type.

/// How a debugging session ended (DEBUGRUN-076).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DebugSessionEnd {
    /// The program ended by itself (DEBUGRUN-023).
    Exited {
        /// Its exit code, when the debugger told one.
        exit_code: Option<i64>,
    },
    /// The user or an agent stopped the session (DEBUGRUN-022).
    Stopped,
    /// The debugger broke down, did not answer, or could not start the program (DEBUGRUN-026).
    DebuggerFailed {
        /// Why, as a sentence.
        reason: String,
    },
}
