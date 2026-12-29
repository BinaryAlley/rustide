//! The [`FollowedConsole`] type.

use gpui::Task;
use rustide_debug_console::{ConsoleScreen, ConsoleWindow};

/// The open console window of one start. Dropping it lets go of the window, which closes at once then (DEBUGRUN-143).
#[derive(Debug)]
pub(crate) struct FollowedConsole {
    /// Brings what the host and the startup hook tell.
    pub(crate) _following: Task<()>,
    /// The number of the start.
    pub(crate) number: u64,
    /// The name of the project whose program it is.
    pub(crate) name: String,
    /// The window.
    pub(crate) window: ConsoleWindow,
    /// What it shows.
    pub(crate) screen: ConsoleScreen,
    /// Whether the host was told the process of the program.
    pub(crate) is_process_told: bool,
    /// Whether the startup hook has said that the program is in the window.
    pub(crate) has_moved: bool,
    /// Gives the window up when the startup hook stays silent, from when the program runs (DEBUGRUN-145).
    pub(crate) hook_limit: Option<Task<()>>,
    /// Whether the program has ended, so that the window waits for a key.
    pub(crate) has_program_ended: bool,
    /// Whether the debugger has let go of the program, which goes on in the window without Rustide following it (DEBUGRUN-161).
    pub(crate) is_detached: bool,
}
