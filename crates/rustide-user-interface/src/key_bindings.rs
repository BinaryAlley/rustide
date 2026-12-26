//! Key bindings: every command's shortcut texts are also the key bindings that run it.

use std::rc::Rc;

use gpui::{Action, App, KeyBinding, KeyBindingContextPredicate, Window};
use rustide_commands::{Command, CommandArguments, CommandId, shortcut_keystrokes};

use crate::{CommandDispatcher, ListUsedLast};

/// A key context that no view has, so that "not in it" holds everywhere.
const NO_CONTEXT: &str = "RustideNoContext";

/// The gpui action every key binding dispatches: run one command. The main window and every floating window handle it.
#[derive(Debug, Clone, PartialEq, Eq, Action)]
#[action(namespace = rustide, no_json, no_register)]
pub struct RunCommandAction {
    /// The command to run.
    pub command: CommandId,
}

/// Binds every shortcut of every registered command to running that command, and returns how many were bound. A
/// shortcut text that is not a valid keystroke is skipped and logged.
///
/// Several commands can have the same keys. Those that are disabled are passed over ([`CommandDispatcher::is_enabled`]), and the first of the others runs:
///
/// 1. The one whose views hold the focus ([`Command::preferred_context`]), so that a key acts on what the user works in.
/// 2. The one whose context ([`Command::shortcut_context`]) has more terms joined by `&&`, so that a key can mean something else while, say, a list is open in
///    the editor.
/// 3. The one that belongs to views which do not hold the focus.
///
/// Where [`Command::further_context`] holds, the command has the same right as in its own context.
///
/// Commands of lists that share their keys are passed over too, unless theirs is the list that was used last ([`ListUsedLast`]).
///
/// When all are disabled, the key does nothing here and goes on to the view that has the focus.
pub fn install_key_bindings(app: &mut App) -> usize {
    let mut places: Vec<(KeyRank, Option<Rc<KeyBindingContextPredicate>>, Command)> = CommandDispatcher::commands(app)
        .into_iter()
        .flat_map(|command| key_places(&command).map(move |(rank, context)| (rank, context, command.clone())))
        .collect();
    // gpui lets the binding added last win among those that match equally deep, so those with the first right go last.
    places.sort_by_key(|(rank, ..)| *rank);
    let mut bindings = Vec::new();
    for (_, context, command) in places {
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

/// The right of a command to keys that others have too, the last right first ([`install_key_bindings`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum KeyRank {
    /// The command belongs to views, wherever the focus is.
    Elsewhere,
    /// The command belongs to no view, and its context has this many terms beside the first.
    InContext(usize),
    /// The command belongs to the views that hold the focus.
    Preferred,
}

/// Returns where the shortcuts of `command` work, each place with its right to them.
fn key_places(command: &Command) -> impl Iterator<Item = (KeyRank, Option<Rc<KeyBindingContextPredicate>>)> + use<> {
    let parsed = |text: &str| KeyBindingContextPredicate::parse(text).ok().map(Rc::new);
    let term_count = command.shortcut_context.map_or(0, |context| context.matches("&&").count());
    let general = if command.preferred_context.is_some() { KeyRank::Elsewhere } else { KeyRank::InContext(term_count) };
    // gpui ranks a binding by how deep its context holds, and one without a context as if it held at the focus itself. This one holds there too, however deep
    // in the views the focus is.
    let preferred = command.preferred_context.map(|context| (KeyRank::Preferred, parsed(&format!("{context} || ({context} > !{NO_CONTEXT})"))));
    let further = command.further_context.map(|context| (general, parsed(context)));
    [(general, command.shortcut_context.and_then(parsed))].into_iter().chain(further).chain(preferred)
}

/// Runs the command of `action`, whose shortcut was pressed in a window. While it is disabled or its keys belong to another list, the next
/// command with the same keys has its turn.
pub(crate) fn run_shortcut(action: &RunCommandAction, _: &mut Window, app: &mut App) {
    if !CommandDispatcher::is_enabled(app, action.command) || !ListUsedLast::takes_keys(app, action.command) {
        app.propagate();
        return;
    }
    let outcome = CommandDispatcher::run(action.command, &CommandArguments::default(), app);
    tracing::debug!(command = %action.command, ?outcome, "shortcut pressed");
}

#[cfg(test)]
#[path = "../tests/unit/key_bindings.rs"]
mod tests;
