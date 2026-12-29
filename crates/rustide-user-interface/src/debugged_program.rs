//! The [`DebuggedProgram`] type.

use std::path::PathBuf;

use rustide_debug_adapter::PauseReason;

use crate::DebugPhase;

/// One of the programs of the debugging session, as [`crate::DebugService::programs`] lists them and the state `debug.programs` tells them (DEBUGRUN-164).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DebuggedProgram {
    /// The number of its start.
    pub start_number: u64,
    /// The project file of the project that was started.
    pub project: PathBuf,
    /// The project's name.
    pub name: String,
    /// The file that was started, as the debugger was given it.
    pub path: String,
    /// The number of its process, once the debugger has told it. The commands name the program by it.
    pub process_id: Option<u32>,
    /// The name of its process, once the debugger has told it.
    pub process_name: Option<String>,
    /// How far it is: starting, running or paused.
    pub phase: DebugPhase,
    /// Why it is paused, while it is.
    pub pause_reason: Option<PauseReason>,
    /// Whether it is the current program.
    pub is_current: bool,
    /// Whether it has stopped by itself while another program was shown, and is shown when the session is to go on (DEBUGRUN-156).
    pub has_unseen_stop: bool,
}
