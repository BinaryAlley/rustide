//! The [`LeftPause`] type.

use std::time::Duration;

use rustide_debug_adapter::{DebuggedThreadId, ThrownException};

use crate::open_decision::DebuggerStop;

/// The pause that the program has left because the debugger said that it runs, while the debugger still owes the answer to the command that let it run. When it
/// refuses that command, the program is in this pause again (DEBUGRUN-076).
#[derive(Debug)]
pub(crate) struct LeftPause {
    /// What the debugger had said of the pause.
    pub(crate) stopped: DebuggerStop,
    /// How long the program had taken to it.
    pub(crate) elapsed_time: Option<Duration>,
    /// The exception that the program was paused at, or why the debugger did not tell it, when it had answered.
    pub(crate) exception: Option<Result<Box<ThrownException>, String>>,
    /// The thread that was chosen in it in place of the one that paused.
    pub(crate) chosen_thread: Option<DebuggedThreadId>,
}
