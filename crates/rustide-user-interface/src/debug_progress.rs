//! The [`DebugProgress`] type.

/// How far the debugging session of a start has come, as the start shows it (DEBUGRUN-077).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DebugProgress {
    /// The debugger is being started, or has not said yet that the program runs.
    Starting,
    /// The program runs or is paused.
    Running {
        /// The process of the program, when the debugger told it.
        process_id: Option<u32>,
    },
    /// The session has ended after the program ran.
    Ended {
        /// The process of the program, when the debugger told it.
        process_id: Option<u32>,
        /// The exit code, when the program ended by itself and the debugger told it.
        exit_code: Option<i64>,
    },
    /// The debugger has let go of the program, which runs on without it (DEBUGRUN-161).
    Detached {
        /// The process of the program, when the debugger told it.
        process_id: Option<u32>,
    },
    /// The debugger could not be started, or the session ended before the program ran.
    NotStarted {
        /// Why, as words that can follow "because": they begin with a small letter and end without a full stop.
        cause: String,
    },
}
