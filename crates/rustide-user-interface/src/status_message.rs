//! The [`StatusMessage`] type.

use gpui::{App, Global, SharedString};
use rustide_commands::{AgentPermission, CommandId};

use crate::AgentPermissions;

/// The text the status bar shows, with the command that a click on it runs when it has one, and what stands in front of it.
///
/// It takes the room that the items of the status bar leave, so in a narrow window it is cut off; the state `shell.status-bar` always has all of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusMessage {
    /// The text.
    text: SharedString,
    /// The command a click on the text runs, if it has one.
    command: Option<CommandId>,
    /// What stands in front of the text while messages come and go, if anything does.
    standing: Option<SharedString>,
    /// What an agent needs to read that, if it tells something of a sensitive text.
    standing_permission: Option<&'static AgentPermission>,
}

impl Global for StatusMessage {}

impl Default for StatusMessage {
    fn default() -> Self {
        Self { text: Self::READY.into(), command: None, standing: None, standing_permission: None }
    }
}

impl StatusMessage {
    /// The text shown while the application is idle.
    pub const READY: &str = "Ready";

    /// Shows `text` in the status bar. A click on it does nothing.
    pub fn set(app: &mut App, text: impl Into<SharedString>) {
        Self::show(app, text.into(), None);
    }

    /// Shows `text` in the status bar until the next message; a click on it runs `command`, such as the one that shows more about what the text says.
    ///
    /// The text is red while `command` is not implemented (NOTDONE-004), and a click does nothing while it is disabled.
    pub fn set_with_command(app: &mut App, text: impl Into<SharedString>, command: CommandId) {
        Self::show(app, text.into(), Some(command));
    }

    /// Puts the status bar back to [`Self::READY`] if it still shows `text` without a command. What somebody else has shown since stays.
    pub fn take_back(app: &mut App, text: &str) {
        if Self::text(app) == text && Self::command(app).is_none() {
            Self::set(app, Self::READY);
        }
    }

    /// Makes `standing` what stands in front of every message until this is called again, or nothing. It is for a short text that goes on being true while
    /// messages come and go, such as how many matches there are (QUICKFIND-013). It is never cut off, and [`Self::READY`] does not show behind it.
    pub fn set_standing_text(app: &mut App, standing: Option<SharedString>) {
        Self::set_standing_text_about(app, standing, None);
    }

    /// Does what [`Self::set_standing_text`] does for a text that tells something of what an agent reads only with `permission`, such as how many matches there
    /// are in a sensitive output ([`crate::ToolWindowText::permission`]). While the permission is off, the state tells an agent that it is withheld.
    pub fn set_standing_text_about(app: &mut App, standing: Option<SharedString>, permission: Option<&'static AgentPermission>) {
        let message = app.try_global::<Self>().cloned().unwrap_or_default();
        if (&message.standing, message.standing_permission) != (&standing, permission) {
            app.set_global(Self { standing, standing_permission: permission, ..message });
        }
    }

    /// Returns the text the status bar shows, without what stands in front of it.
    pub fn text(app: &App) -> SharedString {
        app.try_global::<Self>().map_or_else(|| Self::READY.into(), |message| message.text.clone())
    }

    /// Returns the command that a click on the text runs, if it has one.
    pub fn command(app: &App) -> Option<CommandId> {
        app.try_global::<Self>().and_then(|message| message.command)
    }

    /// Returns what stands in front of the message, if anything does.
    pub fn standing_text(app: &App) -> Option<SharedString> {
        app.try_global::<Self>().and_then(|message| message.standing.clone())
    }

    /// Returns what the state tells whoever reads it now of what stands in front of the message: the text, or that it is withheld.
    pub(crate) fn standing_text_for_reader(app: &App) -> Option<SharedString> {
        let permission = app.try_global::<Self>().and_then(|message| message.standing_permission);
        let checked = permission.map_or(Ok(()), |needed| AgentPermissions::check_reading(app, needed));
        Self::standing_text(app).map(|text| checked.map_or_else(SharedString::from, |()| text))
    }

    /// Shows `text` with `command`, behind what stands in front of it.
    fn show(app: &mut App, text: SharedString, command: Option<CommandId>) {
        let message = app.try_global::<Self>().cloned().unwrap_or_default();
        app.set_global(Self { text, command, ..message });
    }
}
