//! The [`ConsoleEvent`] type.

use crate::{ConsoleScreen, HookStep};

/// Something that Rustide learned from the console host or the startup hook of one window.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConsoleEvent {
    /// The host has greeted, and its window is there.
    HostGreeted,
    /// The window shows something else.
    ScreenChanged(ConsoleScreen),
    /// The hook has greeted. The program has run none of its own code yet.
    HookGreeted,
    /// The program is in the window.
    ProgramMoved,
    /// The program could not be moved into the window and runs without it.
    ProgramNotMoved {
        /// What the hook was doing.
        step: HookStep,
        /// The number of the operating system's error, when there is one.
        system_error: Option<u32>,
    },
}
