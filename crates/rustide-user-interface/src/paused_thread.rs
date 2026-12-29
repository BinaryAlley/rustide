//! The [`PausedThread`] type.

use gpui::App;
use rustide_commands::Guarded;
use rustide_debug_adapter::DebuggedThreadId;

use crate::{AgentPermissions, READ_PROGRAM_OUTPUT};

/// One of the threads of the paused program, as [`crate::DebugService::threads`] lists them and the state `debug.threads` tells them (DEBUGRUN-168).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PausedThread<'thread> {
    /// The number by which the debugger knows it.
    pub id: DebuggedThreadId,
    /// Its name in one line; empty when it has none.
    pub name: &'thread str,
    /// Whether it is the current thread, whose calls are shown.
    pub is_current: bool,
    /// Whether the program has stopped in it.
    pub is_stopped: bool,
}

impl PausedThread<'_> {
    /// Returns the name for whoever reads now. A program can put anything into it, so an agent needs the permission to read what programs write (DEBUGRUN-082).
    ///
    /// # Errors
    ///
    /// Returns the sentence that says which permission an agent lacks.
    pub fn name_for_reader(&self, app: &App) -> Result<String, String> {
        AgentPermissions::read(app, &Guarded::new(self.name.to_owned(), Some(&READ_PROGRAM_OUTPUT))).cloned()
    }

    /// Returns the number in brackets and the name, `<No Name>` in place of an empty one, for whoever reads now. Who may not read the name gets the number
    /// alone.
    pub fn label_for_reader(&self, app: &App) -> String {
        match self.name_for_reader(app) {
            Ok(name) if name.trim().is_empty() => format!("[{}] <No Name>", self.id),
            Ok(name) => format!("[{}] {name}", self.id),
            Err(_) => format!("[{}]", self.id),
        }
    }
}
