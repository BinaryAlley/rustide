//! The [`DebugSessionEvent`] type.

use rustide_debug_adapter::{DebuggedThreadId, OutputCategory};

/// Something that happened in a debugging session, for whoever shows the session.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DebugSessionEvent {
    /// The session is in another state, or more is known of its program: read it from the session.
    StateChanged,
    /// What the session knows of the frames of the thread that paused changed.
    FramesChanged,
    /// What the session knows of breakpoints changed: which there are, or what the debugger says about one.
    BreakpointsChanged,
    /// The program or the debugger wrote `text`, which is one or more whole lines, or what was left of a line when the session ended (DEBUGRUN-006).
    Output {
        /// Who wrote it, and where.
        category: OutputCategory,
        /// What was written.
        text: String,
    },
    /// The program loaded a module (DEBUGRUN-025).
    ModuleLoaded {
        /// The module's file name.
        name: String,
        /// Where the module was loaded from.
        path: String,
        /// What the debugger says about the module's symbols, in its own words, when it says anything.
        symbol_status: Option<String>,
    },
    /// A thread of the program ended (DEBUGRUN-025).
    ThreadEnded {
        /// The thread.
        thread_id: DebuggedThreadId,
    },
    /// The debugger refused to do what a command asked for. The session goes on as it was.
    CommandRefused {
        /// What was not done and why, as a sentence with the debugger's own words.
        reason: String,
    },
}
