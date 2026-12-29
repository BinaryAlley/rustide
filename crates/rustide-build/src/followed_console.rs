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
    /// What has become of the program.
    pub(crate) program: ConsoleProgram,
}

/// What has become of the program in a console window.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ConsoleProgram {
    /// Rustide follows it.
    Followed,
    /// It has ended, so that the window waits for a key.
    Ended,
    /// The debugger has let go of it, and it goes on in the window without Rustide following it (DEBUGRUN-161).
    Detached,
}
