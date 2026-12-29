//! The [`DebugSessionEnd`] type.

/// How a debugging session ended (DEBUGRUN-076).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DebugSessionEnd {
    /// The program ended by itself (DEBUGRUN-023).
    Exited {
        /// Its exit code, when the debugger told one that is the program's: not the 0 after an unhandled exception (DEBUGRUN-063).
        exit_code: Option<i64>,
    },
    /// The user or an agent stopped the session (DEBUGRUN-022).
    Stopped,
    /// The debugger has let go of the program, which runs on without it (DEBUGRUN-161).
    Detached,
    /// The debugger broke down, did not answer, or could not start the program (DEBUGRUN-026).
    DebuggerFailed {
        /// Why, as a sentence.
        reason: String,
    },
    /// The debugger could not be started, or went or refused before it took up the conversation. No session has begun then: the debugger was never
    /// handed the program (DEBUGRUN-076, DEBUGRUN-077).
    DebuggerNotStarted {
        /// Why, as a sentence.
        reason: String,
    },
}
