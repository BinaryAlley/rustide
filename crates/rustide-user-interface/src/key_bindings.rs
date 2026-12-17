//! Key bindings: every command's shortcut text is also the key binding that runs it.

use std::rc::Rc;

use gpui::{Action, App, KeyBinding, KeyBindingContextPredicate};
use rustide_commands::{CommandId, shortcut_keystrokes};

use crate::CommandDispatcher;

/// The gpui action every key binding dispatches: run one command. The main window handles it.
#[derive(Debug, Clone, PartialEq, Eq, Action)]
#[action(namespace = rustide, no_json, no_register)]
pub struct RunCommandAction {
    /// The command to run.
    pub command: CommandId,
}

/// Binds the shortcut of every registered command to running that command, and returns how many were bound. A
/// shortcut text that is not a valid keystroke is skipped and logged.
pub fn install_key_bindings(app: &mut App) -> usize {
    let mut bindings = Vec::new();
    for command in CommandDispatcher::commands(app) {
        let Some(keystrokes) = command.shortcut.and_then(shortcut_keystrokes) else { continue };
        let context = command.shortcut_context.and_then(|context| KeyBindingContextPredicate::parse(context).ok()).map(Rc::new);
        match KeyBinding::load(&keystrokes, Box::new(RunCommandAction { command: command.id }), context, false, None, app) {
            Ok(binding) => bindings.push(binding),
            Err(error) => tracing::warn!(%error, id = %command.id, "a shortcut cannot be bound"),
        }
    }
    let count = bindings.len();
    app.bind_keys(bindings);
    count
}

#[cfg(test)]
#[path = "../tests/unit/key_bindings.rs"]
mod tests;
