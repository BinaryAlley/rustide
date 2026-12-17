//! The [`CommandDispatcher`] type.

use std::{collections::HashMap, fmt, rc::Rc};

use gpui::{App, Global};
use rustide_commands::{Command, CommandArguments, CommandAvailability, CommandError, CommandId, CommandOutcome, CommandRegistry};

use crate::StatusMessage;

/// What runs when a command is run: it gets the command's arguments and returns why it could not run, if it could
/// not. Handlers need no window, so commands work headless (AGENTS.md rule 22).
pub type CommandHandler = Rc<dyn Fn(&CommandArguments, &mut App) -> Result<(), String>>;

/// Runs commands by identifier. Every menu row, toolbar button, key binding and automation request goes through it.
#[derive(Default)]
pub struct CommandDispatcher {
    /// Every registered command.
    registry: CommandRegistry,
    /// The handler of each command that has one.
    handlers: HashMap<CommandId, CommandHandler>,
}

impl fmt::Debug for CommandDispatcher {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.debug_struct("CommandDispatcher").field("registry", &self.registry).field("handler_count", &self.handlers.len()).finish()
    }
}

impl Global for CommandDispatcher {}

impl CommandDispatcher {
    /// Registers `command` with the dispatcher of `app`, run by `handler` when it has one.
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::DuplicateId`] when a command with the same identifier is already registered.
    pub fn register(app: &mut App, command: Command, handler: Option<CommandHandler>) -> Result<(), CommandError> {
        let id = command.id;
        let dispatcher = app.default_global::<Self>();
        dispatcher.registry.register(command)?;
        if let Some(handler) = handler {
            dispatcher.handlers.insert(id, handler);
        }
        Ok(())
    }

    /// Returns the command `id`, or `None` when it is not registered.
    pub fn command(app: &App, id: CommandId) -> Option<Command> {
        app.try_global::<Self>().and_then(|dispatcher| dispatcher.registry.get(id).cloned())
    }

    /// Returns every registered command, sorted by identifier.
    pub fn commands(app: &App) -> Vec<Command> {
        let mut commands: Vec<Command> = app.try_global::<Self>().map_or_else(Vec::new, |dispatcher| dispatcher.registry.commands().cloned().collect());
        commands.sort_by_key(|command| command.id);
        commands
    }

    /// Runs the command `id` with `arguments`. A command that is not implemented, has no handler, or cannot run shows
    /// a status bar message saying so, and the outcome says the same.
    pub fn run(id: CommandId, arguments: &CommandArguments, app: &mut App) -> CommandOutcome {
        let Some(command) = Self::command(app, id) else {
            tracing::warn!(%id, "a command that is not registered was run");
            return CommandOutcome::Unknown;
        };
        let handler = app.try_global::<Self>().and_then(|dispatcher| dispatcher.handlers.get(&id).map(Rc::clone));
        let outcome = match handler {
            Some(handler) if command.availability == CommandAvailability::Available => match command.check_arguments(arguments) {
                Ok(()) => handler(arguments, app).map_or_else(|message| CommandOutcome::Failed { message }, |()| CommandOutcome::Completed),
                Err(error) => CommandOutcome::Failed { message: error.to_string() },
            },
            Some(_) | None => CommandOutcome::NotImplemented { message: not_available_message(command.label) },
        };
        match &outcome {
            CommandOutcome::NotImplemented { message } | CommandOutcome::Failed { message } => StatusMessage::set(app, message.clone()),
            CommandOutcome::Completed | CommandOutcome::Unknown => {}
        }
        outcome
    }
}

/// Returns the status bar message for a command labelled `label` that does nothing yet.
pub(crate) fn not_available_message(label: &str) -> String {
    format!("{} is not available in Rustide yet.", label.trim_end_matches("..."))
}

#[cfg(test)]
#[path = "../tests/unit/command_dispatcher.rs"]
mod tests;
