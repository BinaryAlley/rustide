//! The [`DebuggedProgram`] type.

use std::path::{Path, PathBuf};

use rustide_debug_adapter::PauseReason;
use rustide_workspace::in_one_line;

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

impl DebuggedProgram {
    /// Returns the number of the process in brackets and its file name, or the name alone until the debugger has told the number (DEBUGRUN-011).
    pub fn process_label(&self) -> String {
        let name = self.process_file_name();
        self.process_id.map_or_else(|| name.clone(), |process_id| format!("[{process_id}] {name}"))
    }

    /// Returns the file name of the process, or that of the file that was started until the debugger has told the process, in one line (PROCESSES-003).
    pub fn process_file_name(&self) -> String {
        let told = self.process_name.as_deref().filter(|name| !name.is_empty()).unwrap_or(&self.path);
        in_one_line(&Path::new(told).file_name().map_or_else(|| told.into(), |name| name.to_string_lossy()))
    }
}
