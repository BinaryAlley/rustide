//! The [`DebuggedProgramEvent`] type.

use rustide_debug_adapter::{DebuggedThreadId, OutputCategory, PauseReason};
use rustide_workspace::DebugStepKind;

/// Something that happened to the debugged program, as [`crate::DebugService`] tells it to whoever subscribes to the service, in the order in which it
/// happened.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DebuggedProgramEvent {
    /// A session has begun. The program does not run yet.
    SessionBegan,
    /// The debugger has told which process the program is: the program's own, never the debugger's.
    ProcessKnown {
        /// The number of the process.
        process_id: u32,
    },
    /// The program runs: for the first time, or on after a pause.
    Ran {
        /// The step that it was asked to take; `None` when it was started or let run on.
        step: Option<DebugStepKind>,
    },
    /// The program has paused for the user. Where it is follows later ([`crate::DebugService::paused_frames`]).
    Paused {
        /// Why.
        reason: PauseReason,
        /// The thread that has paused it, if the debugger names one.
        thread_id: Option<DebuggedThreadId>,
    },
    /// The program has written something, or the debugger has said something. It can hold what is private: an agent gets it only with the permission
    /// [`crate::READ_PROGRAM_OUTPUT`] (DEBUGRUN-082).
    Wrote {
        /// Where it was written.
        category: OutputCategory,
        /// The text as it came, with its line ends. Of a line that is not at its end yet, the rest follows.
        text: String,
    },
    /// The session has ended, however it did.
    SessionEnded,
}
