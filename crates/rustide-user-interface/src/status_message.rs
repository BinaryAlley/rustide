//! The [`StatusMessage`] type.

use gpui::{App, Global, SharedString};
use rustide_commands::CommandId;

/// The text the status bar shows, with the command that a click on it runs when it has one.
///
/// It takes the room that the items of the status bar leave, so in a narrow window it is cut off; the state `shell.status-bar` always has all of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusMessage {
    /// The text.
    text: SharedString,
    /// The command a click on the text runs, if it has one.
    command: Option<CommandId>,
}

impl Global for StatusMessage {}

impl Default for StatusMessage {
    fn default() -> Self {
        Self { text: Self::READY.into(), command: None }
    }
}

impl StatusMessage {
    /// The text shown while the application is idle.
    pub const READY: &str = "Ready";

    /// Shows `text` in the status bar. A click on it does nothing.
    pub fn set(app: &mut App, text: impl Into<SharedString>) {
        app.set_global(Self { text: text.into(), command: None });
    }

    /// Shows `text` in the status bar until the next message; a click on it runs `command`, such as the one that shows more about what the text says.
    ///
    /// The text is red while `command` is not implemented (NOTDONE-004), and a click does nothing while it is disabled.
    pub fn set_with_command(app: &mut App, text: impl Into<SharedString>, command: CommandId) {
        app.set_global(Self { text: text.into(), command: Some(command) });
    }

    /// Returns the text the status bar shows.
    pub fn text(app: &App) -> SharedString {
        app.try_global::<Self>().map_or_else(|| Self::READY.into(), |message| message.text.clone())
    }

    /// Returns the command that a click on the text runs, if it has one.
    pub fn command(app: &App) -> Option<CommandId> {
        app.try_global::<Self>().and_then(|message| message.command)
    }
}
