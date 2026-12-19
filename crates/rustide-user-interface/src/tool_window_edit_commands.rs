//! The [`ToolWindowEditCommands`] type.

use std::collections::BTreeMap;

use gpui::{App, Global};
use rustide_commands::{CommandArguments, CommandId, CommandOutcome};

use crate::{CommandDispatcher, ToolWindowId};

/// What the rows of the Edit menu that act on what the user works in do in a tool window (MENUBAR-030): the tool window's own commands for them.
///
/// This is the editing extension point of tool windows. Its contract:
///
/// - A tool window is registered with pairs of an Edit menu command, such as `edit.select-all`, and its own command for it
///   ([`crate::RegisteredToolWindow::with_edit_commands`]). Cut, Copy, Paste, Duplicate, Delete and Select All ask for them.
/// - While the user works in the tool window, also while the menu is open, the row runs the tool window's command without arguments, and is enabled when that
///   command is implemented and enabled. A row that the tool window names no command for is disabled, and never changes the document behind it.
/// - In a text field inside the tool window the rows act on the text, not on the tool window.
/// - The keys of the Edit menu work in the text editor. The tool window's command has the same shortcut, in the tool window's own key context.
#[derive(Debug, Clone, Copy)]
pub struct ToolWindowEditCommands {
    /// The tool window's command for each Edit menu command it answers.
    commands: &'static [(CommandId, CommandId)],
}

/// The commands of each tool window that registered some.
#[derive(Debug, Default)]
struct RegisteredEditCommands(BTreeMap<ToolWindowId, &'static [(CommandId, CommandId)]>);

impl Global for RegisteredEditCommands {}

impl ToolWindowEditCommands {
    /// Returns the tool window's command for the Edit menu command `edit_command`, if it has one.
    pub fn command_for(self, edit_command: CommandId) -> Option<CommandId> {
        self.commands.iter().find(|(asked, _)| *asked == edit_command).map(|(_, command)| *command)
    }

    /// Returns whether the tool window can do `edit_command` right now.
    pub fn is_enabled(self, edit_command: CommandId, app: &App) -> bool {
        self.command_for(edit_command).is_some_and(|command| CommandDispatcher::is_implemented(app, command) && CommandDispatcher::is_enabled(app, command))
    }

    /// Runs the tool window's command for `edit_command`.
    ///
    /// # Errors
    ///
    /// Returns why nothing happened: the tool window has no such command, or it failed.
    pub fn run(self, edit_command: CommandId, app: &mut App) -> Result<(), String> {
        let command = self.command_for(edit_command).ok_or_else(|| "The tool window in use has no command for this.".to_owned())?;
        match CommandDispatcher::run(command, &CommandArguments::default(), app) {
            CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } => Ok(()),
            CommandOutcome::NotImplemented { message } | CommandOutcome::Failed { message } => Err(message),
            CommandOutcome::Unknown => Err(format!("The command {command} of the tool window in use is not registered.")),
        }
    }

    /// Makes the tool window `id` answer Edit menu commands with `commands`.
    pub(crate) fn add_tool_window(app: &mut App, id: ToolWindowId, commands: &'static [(CommandId, CommandId)]) {
        app.default_global::<RegisteredEditCommands>().0.insert(id, commands);
    }

    /// Returns the commands of the tool window `id`, which may be none.
    pub(crate) fn of_tool_window(app: &App, id: ToolWindowId) -> Self {
        Self { commands: app.try_global::<RegisteredEditCommands>().and_then(|registered| registered.0.get(&id).copied()).unwrap_or_default() }
    }
}
