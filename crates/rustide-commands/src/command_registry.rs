//! The [`CommandRegistry`] type.

use std::collections::HashMap;

use crate::{Command, CommandAvailability, CommandError, CommandId};

/// Every command the application knows, by identifier. Built-in features and extensions register theirs the same way.
#[derive(Debug, Clone, Default)]
pub struct CommandRegistry {
    /// The commands, by identifier.
    commands: HashMap<CommandId, Command>,
}

impl CommandRegistry {
    /// Adds `command`.
    ///
    /// # Errors
    ///
    /// Returns [`CommandError::DuplicateId`] when a command with the same identifier is already registered; the
    /// registry is then unchanged.
    pub fn register(&mut self, command: Command) -> Result<(), CommandError> {
        if self.commands.contains_key(&command.id) {
            return Err(CommandError::DuplicateId { id: command.id });
        }
        self.commands.insert(command.id, command);
        Ok(())
    }

    /// Adds every command of `commands`, stopping at the first that fails.
    ///
    /// # Errors
    ///
    /// Returns the error of the first command that cannot be registered; the commands before it stay registered.
    pub fn register_all(&mut self, commands: impl IntoIterator<Item = Command>) -> Result<(), CommandError> {
        commands.into_iter().try_for_each(|command| self.register(command))
    }

    /// Returns the command `id`, or `None` when no such command is registered.
    pub fn get(&self, id: CommandId) -> Option<&Command> {
        self.commands.get(&id)
    }

    /// Returns whether the command `id` is registered as available. A command registered as not implemented, and an id
    /// that is not registered at all, are not implemented: controls that run them are marked as such (NOTDONE-005).
    ///
    /// The registry knows only what was registered; whether something handles the command is up to whoever runs it.
    pub fn is_implemented(&self, id: CommandId) -> bool {
        self.commands.get(&id).is_some_and(|command| command.availability == CommandAvailability::Available)
    }

    /// Returns every registered command, in no particular order.
    pub fn commands(&self) -> impl Iterator<Item = &Command> {
        self.commands.values()
    }

    /// Returns the number of registered commands.
    pub fn length(&self) -> usize {
        self.commands.len()
    }
}

#[cfg(test)]
#[path = "../tests/unit/command_registry.rs"]
mod tests;
