//! The commands of Undo and Redo, their toolbar buttons and the states of their steps (specs/shell/undo-redo.md).

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{Command, CommandError, CommandId, CommandParameter, ParameterKind};

use crate::{
    CommandDispatcher, CommandHandler, DocumentWell, LongStateReader, StateRegistry, ToolbarButton, ToolbarItem, UndoDirection,
    shell_commands::command_tooltip, undo_service::UndoService,
};

/// Edit > Undo (Ctrl+Z): takes back the last step (UNDOREDO-008).
pub const UNDO: CommandId = CommandId::new("edit.undo");
/// Edit > Redo (Ctrl+Y): makes the step taken back last again (UNDOREDO-008).
pub const REDO: CommandId = CommandId::new("edit.redo");
/// Takes back several steps at once: a click on a row of the Undo list (UNDOREDO-023, UNDOREDO-060).
pub const UNDO_STEPS: CommandId = CommandId::new("edit.undo-steps");
/// Makes several steps again at once: a click on a row of the Redo list (UNDOREDO-023, UNDOREDO-060).
pub const REDO_STEPS: CommandId = CommandId::new("edit.redo-steps");
/// Opens the list of the steps that can be undone: Undo's drop-down part (UNDOREDO-020).
pub const UNDO_LIST: CommandId = CommandId::new("edit.undo-list");
/// Opens the list of the steps that can be redone: Redo's drop-down part (UNDOREDO-020).
pub const REDO_LIST: CommandId = CommandId::new("edit.redo-list");
/// Closes the Undo list without doing anything (UNDOREDO-028).
pub const CLOSE_UNDO_LIST: CommandId = CommandId::new("edit.close-undo-list");
/// Closes the Redo list without doing anything (UNDOREDO-028).
pub const CLOSE_REDO_LIST: CommandId = CommandId::new("edit.close-redo-list");

/// The input that names the document to act on.
const PATH_PARAMETER: CommandParameter = CommandParameter {
    name: "path",
    description: "The path of an open document, as the state shell.documents lists it; without one the command acts on what the user works in: a text field, or the active document.",
    kind: ParameterKind::Path,
    is_required: false,
};

/// The input of Undo and Redo.
const PATH_PARAMETERS: &[CommandParameter] = &[PATH_PARAMETER];

/// The input of the commands that take several steps.
const COUNT_PARAMETERS: &[CommandParameter] = &[
    CommandParameter {
        name: "count",
        description: "How many steps to take at once: a whole number from 1 to the stepCount of the state shell.undo-steps or shell.redo-steps.",
        kind: ParameterKind::Text,
        is_required: true,
    },
    PATH_PARAMETER,
];

/// What belongs to one of the two directions.
struct DirectionCommands {
    /// The direction.
    direction: UndoDirection,
    /// The command that takes one step.
    one: Command,
    /// The command that takes several steps.
    several: Command,
    /// The command that opens the list.
    list: Command,
    /// The command that closes the list.
    close_list: Command,
    /// The identifier of the state that shows the steps.
    state: &'static str,
    /// What that state shows.
    state_description: &'static str,
}

/// Creates the undo service over `documents`, and registers the commands and the states of Undo and Redo. Each command that takes one step or opens a list is
/// enabled while there is a step to take (UNDOREDO-013).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of the commands or states is already registered.
pub(crate) fn register_undo_commands(app: &mut App, documents: &Entity<DocumentWell>) -> Result<(), CommandError> {
    let service = UndoService::create(app, documents);
    for commands in [undo_direction_commands(), redo_direction_commands()] {
        register_direction(app, &service, commands)?;
    }
    Ok(())
}

/// Returns the third group of the main toolbar, Undo and Redo, each with its list, and the separator after it (UNDOREDO-001 to UNDOREDO-006).
pub(crate) fn undo_toolbar_group(app: &App) -> Vec<ToolbarItem> {
    let service = UndoService::global(app);
    let is_open = |direction| service.as_ref().is_some_and(|service| service.read(app).is_list_open(direction));
    vec![
        ToolbarItem::Button(
            ToolbarButton::new(UNDO, "undo", command_tooltip(UNDO, app))
                .with_disabled_icon("undo-disabled")
                .with_drop_down_command(UNDO_LIST)
                .drop_down_open(is_open(UndoDirection::Undo))
                .with_row_height(),
        ),
        ToolbarItem::Button(
            ToolbarButton::new(REDO, "redo", command_tooltip(REDO, app))
                .with_disabled_icon("redo-disabled")
                .with_drop_down_command(REDO_LIST)
                .drop_down_open(is_open(UndoDirection::Redo))
                .with_row_height(),
        ),
        ToolbarItem::Separator,
    ]
}

/// Returns what belongs to Undo (UNDOREDO-009, UNDOREDO-060, UNDOREDO-063).
fn undo_direction_commands() -> DirectionCommands {
    DirectionCommands {
        direction: UndoDirection::Undo,
        one: Command::new(UNDO, "Undo").with_shortcut("Ctrl+Z").with_more_shortcuts(&["Alt+Backspace"]).with_icon("undo"),
        several: Command::new(UNDO_STEPS, "Undo Steps"),
        list: Command::new(UNDO_LIST, "Undo List"),
        close_list: Command::new(CLOSE_UNDO_LIST, "Close Undo List"),
        state: "shell.undo-steps",
        state_description: "The steps Undo can take back, the most recent first, each with its name; what their history belongs to, a document, a text field or nothing; and whether the Undo list is open, how many of its rows are selected and its count line.",
    }
}

/// Returns what belongs to Redo (UNDOREDO-009, UNDOREDO-060, UNDOREDO-063).
fn redo_direction_commands() -> DirectionCommands {
    DirectionCommands {
        direction: UndoDirection::Redo,
        one: Command::new(REDO, "Redo").with_shortcut("Ctrl+Y").with_more_shortcuts(&["Ctrl+Shift+Z", "Shift+Alt+Backspace"]).with_icon("redo"),
        several: Command::new(REDO_STEPS, "Redo Steps"),
        list: Command::new(REDO_LIST, "Redo List"),
        close_list: Command::new(CLOSE_REDO_LIST, "Close Redo List"),
        state: "shell.redo-steps",
        state_description: "The steps Redo can make again, the one it makes next first, each with its name; what their history belongs to, a document, a text field or nothing; and whether the Redo list is open, how many of its rows are selected and its count line.",
    }
}

/// Registers `commands` and the state of their steps, which act on and read `service`.
fn register_direction(app: &mut App, service: &Entity<UndoService>, commands: DirectionCommands) -> Result<(), CommandError> {
    let DirectionCommands { direction, one, several, list, close_list, state, state_description } = commands;
    for id in [one.id, list.id] {
        CommandDispatcher::set_enablement(app, id, Rc::new(move |enabled_app| UndoService::step_count(direction, enabled_app) > 0));
    }
    let take_one: CommandHandler = Rc::new(move |arguments, handler_app| UndoService::take_steps(direction, 1, arguments.get("path"), handler_app));
    CommandDispatcher::register(app, one.with_parameters(PATH_PARAMETERS), Some(take_one))?;
    let take_several: CommandHandler = Rc::new(move |arguments, handler_app| {
        let count = parse_step_count(arguments.get("count").unwrap_or_default())?;
        UndoService::take_steps(direction, count, arguments.get("path"), handler_app)
    });
    CommandDispatcher::register(app, several.with_parameters(COUNT_PARAMETERS), Some(take_several))?;
    let opening = service.clone();
    let open: CommandHandler = Rc::new(move |_, handler_app| opening.update(handler_app, |opened, context| opened.open_list(direction, context)));
    CommandDispatcher::register(app, list, Some(open))?;
    let closing = service.clone();
    let close: CommandHandler = Rc::new(move |_, handler_app| {
        closing.update(handler_app, |closed, context| closed.close_list(direction, context));
        Ok(())
    });
    CommandDispatcher::register(app, close_list, Some(close))?;
    let read_service = service.clone();
    let reader: LongStateReader = Rc::new(move |reader_app, part| read_service.read(reader_app).to_json(direction, part, reader_app));
    StateRegistry::register_long(app, state, state_description, reader).map_err(|_| CommandError::DuplicateId { id: CommandId::new(state) })
}

/// Returns the number of steps that `text`, the value of the argument `count`, asks for, or why it asks for none (UNDOREDO-062).
fn parse_step_count(text: &str) -> Result<usize, String> {
    let is_number = !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    // A number too large to count with is larger than any history, so it is refused as too large.
    let count = if is_number { text.parse::<usize>().unwrap_or(usize::MAX) } else { 0 };
    if count == 0 { Err(format!("count must be a whole number of 1 or more, not \"{text}\".")) } else { Ok(count) }
}

#[cfg(test)]
#[path = "../tests/unit/undo_commands.rs"]
mod tests;
