//! The [`StatusMessage`] type.

use gpui::{App, Global, SharedString};
use rustide_commands::{CommandId, Guarded, ReadingNeeds};

use crate::AgentPermissions;

/// The text the status bar shows, with the command that a click on it runs when it has one, and what stands in front of it.
///
/// It takes the room that the items of the status bar leave, so in a narrow window it is cut off; the state `shell.status-bar` always has all of it.
///
/// A message that names something which is kept from AI agents, or tells something of it, is shown with [`Self::set_guarded`]. A person sees it as every other.
/// An agent that may not read it gets the last message that everybody may read, as if the guarded one had never come: even that there is one would tell
/// something, such as that a text was not found (DEBUGRUN-082).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StatusMessage {
    /// The message.
    shown: Guarded<Message>,
    /// The last message that everybody may read, which is told in place of a guarded one.
    open: Message,
    /// What stands in front of the text while messages come and go, if anything does. That there is nothing can be guarded, too.
    standing: Guarded<Option<SharedString>>,
}

/// A message, which is there until the next one.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Message {
    /// The text.
    text: SharedString,
    /// The command a click on the text runs, if it has one.
    command: Option<CommandId>,
}

impl Global for StatusMessage {}

impl Default for Message {
    fn default() -> Self {
        Self { text: StatusMessage::READY.into(), command: None }
    }
}

impl Message {
    /// Returns whether this is `text` without a command.
    fn is_only(&self, text: &str) -> bool {
        self.text == text && self.command.is_none()
    }
}

impl StatusMessage {
    /// The text shown while the application is idle.
    pub const READY: &str = "Ready";

    /// Returns what the status bar shows now, to show it again later with [`Self::restore`].
    pub fn current(app: &App) -> Self {
        app.try_global::<Self>().cloned().unwrap_or_default()
    }

    /// Shows `text` in the status bar. A click on it does nothing.
    pub fn set(app: &mut App, text: impl Into<SharedString>) {
        Self::show(app, Guarded::open(Message { text: text.into(), command: None }));
    }

    /// Shows `text` in the status bar until the next message; a click on it runs `command`, such as the one that shows more about what the text says.
    ///
    /// The text is red while `command` is not implemented (NOTDONE-004), and a click does nothing while it is disabled.
    pub fn set_with_command(app: &mut App, text: impl Into<SharedString>, command: CommandId) {
        Self::show(app, Guarded::open(Message { text: text.into(), command: Some(command) }));
    }

    /// Does what [`Self::set`] does for a text that can name or tell something which is kept from AI agents.
    pub fn set_guarded(app: &mut App, text: Guarded<String>) {
        Self::show(app, text.map(|shown| Message { text: shown.into(), command: None }));
    }

    /// Shows the message of `earlier` again, as [`Self::current`] has returned it, with its command and what an agent needs to read it. What stands in front of
    /// the message stays as it is now.
    pub fn restore(app: &mut App, earlier: Self) {
        let standing = Self::current(app).standing;
        app.set_global(Self { standing, ..earlier });
    }

    /// Puts the status bar back to [`Self::READY`] if it still shows `text` without a command. What somebody else has shown since stays.
    pub fn take_back(app: &mut App, text: &str) {
        let mut message = Self::current(app);
        if message.shown.unguarded().is_only(text) {
            // What was guarded stays so, because an agent would see otherwise that there was something to take back.
            message.shown = message.shown.with_value(Message::default());
        }
        if message.open.is_only(text) {
            message.open = Message::default();
        }
        if message != Self::current(app) {
            app.set_global(message);
        }
    }

    /// Makes `standing` what stands in front of every message until this is called again, or nothing. It is for a short text that goes on being true while
    /// messages come and go, such as how many matches there are (QUICKFIND-013). It is never cut off, and [`Self::READY`] does not show behind it.
    pub fn set_standing_text(app: &mut App, standing: Option<SharedString>) {
        Self::set_standing_text_about(app, standing, None);
    }

    /// Does what [`Self::set_standing_text`] does for a text that tells something of what an agent reads only with `needs`, such as how many matches there are
    /// in a sensitive output ([`crate::ToolWindowText::permission`]). While a permission of these is off, the state tells an agent that it is withheld. It does
    /// so in the same words when `standing` is `None`, because that there is no number tells something as well, such as that a text is no expression.
    pub fn set_standing_text_about(app: &mut App, standing: Option<SharedString>, needs: impl Into<ReadingNeeds>) {
        let message = Self::current(app);
        let guarded = Guarded::new(standing, needs);
        if message.standing != guarded {
            app.set_global(Self { standing: guarded, ..message });
        }
    }

    /// Returns the text the status bar shows the person, without what stands in front of it. An agent is told [`Self::text_for_reader`].
    pub fn text(app: &App) -> SharedString {
        app.try_global::<Self>().map_or_else(|| Self::READY.into(), |message| message.shown.unguarded().text.clone())
    }

    /// Returns the text of the status bar for whoever reads it now, without what stands in front of it: the one it shows, or for an agent that may not read
    /// that one the last that everybody may read.
    pub fn text_for_reader(app: &App) -> SharedString {
        Self::message_for_reader(app).text
    }

    /// Returns the command that a click on the text runs, if it has one.
    pub fn command(app: &App) -> Option<CommandId> {
        app.try_global::<Self>().and_then(|message| message.shown.unguarded().command)
    }

    /// Returns the command that belongs to [`Self::text_for_reader`], if it has one.
    pub(crate) fn command_for_reader(app: &App) -> Option<CommandId> {
        Self::message_for_reader(app).command
    }

    /// Returns what stands in front of the message, if anything does.
    pub fn standing_text(app: &App) -> Option<SharedString> {
        app.try_global::<Self>().and_then(|message| message.standing.unguarded().clone())
    }

    /// Returns what the state tells whoever reads it now of what stands in front of the message: the text, or that it is withheld.
    pub(crate) fn standing_text_for_reader(app: &App) -> Option<SharedString> {
        AgentPermissions::read(app, &app.try_global::<Self>()?.standing).cloned().unwrap_or_else(|withheld| Some(withheld.into()))
    }

    /// Returns the message for whoever reads the status bar now.
    fn message_for_reader(app: &App) -> Message {
        let Self { shown, open, .. } = Self::current(app);
        AgentPermissions::read(app, &shown).cloned().unwrap_or(open)
    }

    /// Shows `message`, behind what stands in front of it.
    fn show(app: &mut App, message: Guarded<Message>) {
        let Self { open, standing, .. } = Self::current(app);
        let open = message.clone().into_open().unwrap_or(open);
        app.set_global(Self { shown: message, open, standing });
    }
}
