//! Key bindings: every command's shortcut texts are also the key bindings that run it.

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

/// Binds every shortcut of every registered command to running that command, and returns how many were bound. A
/// shortcut text that is not a valid keystroke is skipped and logged. When two commands share keys in contexts that
/// both hold, the one whose context has more terms joined by `&&` wins, so a key can mean something else while, say,
/// a list is open in the editor.
pub fn install_key_bindings(app: &mut App) -> usize {
    let mut commands = CommandDispatcher::commands(app);
    // gpui lets the binding added last win among those that match equally deep, so the narrower contexts go last.
    commands.sort_by_key(|command| command.shortcut_context.map_or(0, |context| context.matches("&&").count()));
    let mut bindings = Vec::new();
    for command in commands {
        let context = command.shortcut_context.and_then(|context| KeyBindingContextPredicate::parse(context).ok()).map(Rc::new);
        for shortcut in command.shortcut.iter().chain(command.more_shortcuts) {
            let Some(keystrokes) = shortcut_keystrokes(shortcut) else { continue };
            match KeyBinding::load(&keystrokes, Box::new(RunCommandAction { command: command.id }), context.clone(), false, None, app) {
                Ok(binding) => bindings.push(binding),
                Err(error) => tracing::warn!(%error, id = %command.id, "a shortcut cannot be bound"),
            }
        }
    }
    let count = bindings.len();
    app.bind_keys(bindings);
    count
}

#[cfg(test)]
#[path = "../tests/unit/key_bindings.rs"]
mod tests;
