//! The commands that set a breakpoint with a setting, which the menu of the empty margin has (BREAKPOINT-100, BREAKPOINT-106).

use std::rc::Rc;

use gpui::App;
use rustide_commands::{Command, CommandArguments, CommandId, CommandOutcome, MenuCommandRow, MenuItem};
use rustide_user_interface::{BreakpointId, CommandDispatcher, RegistrationError, StatusMessage};

use crate::{
    breakpoint_target::{BreakpointTarget, PLACE_PARAMETERS},
    condition_commands::{ON, SET_ONCE_HIT},
    row_argument::RowArgument,
    run_to_place::EDITOR_KEY_CONTEXT,
    settings_box::BoxStart,
    settings_box_commands::SettingsBoxes,
    statement_search::find_statement,
};

/// Sets a breakpoint and opens its box with a condition to edit.
const INSERT_CONDITIONAL: CommandId = CommandId::new("debug.insert-conditional-breakpoint");
/// Sets a breakpoint and opens its box with a message to edit.
const INSERT_TRACEPOINT: CommandId = CommandId::new("debug.insert-tracepoint");
/// Sets a breakpoint that is switched off once hit.
const INSERT_TEMPORARY: CommandId = CommandId::new("debug.insert-temporary-breakpoint");
/// Sets a breakpoint and opens its box with the list of those that it can wait for.
const INSERT_DEPENDENT: CommandId = CommandId::new("debug.insert-dependent-breakpoint");

/// The commands in the order of the menu, each with its label, its glyph and what its box is opened for; the temporary one opens none.
const INSERTING: [(CommandId, &str, &str, Option<BoxStart>); 4] = [
    (INSERT_CONDITIONAL, "Insert Conditional Breakpoint", "breakpoint-conditional", Some(BoxStart::Condition)),
    (INSERT_TRACEPOINT, "Insert Tracepoint", "tracepoint", Some(BoxStart::Message)),
    (INSERT_TEMPORARY, "Insert Temporary Breakpoint", "breakpoint-temporary", None),
    (INSERT_DEPENDENT, "Insert Dependent Breakpoint", "breakpoint-dependent", Some(BoxStart::Waiting)),
];

/// The shortcuts of the commands that have one, which work at the caret of the text editor (BREAKPOINT-106).
const SHORTCUTS: [(CommandId, &str); 2] = [(INSERT_TEMPORARY, "Shift+Alt+F9, T"), (INSERT_DEPENDENT, "Shift+Alt+F9, D")];

/// Returns the menu of the margin beside a line without a breakpoint. `row` makes the row of a command for that line.
pub(crate) fn inserting_menu(row: impl Fn(CommandId) -> MenuCommandRow) -> Vec<MenuItem> {
    INSERTING.map(|(command, ..)| MenuItem::CommandRow(row(command))).to_vec()
}

/// Sets a breakpoint on the line that `arguments` name, or takes the one that is there, and then opens its box in `boxes` for `start`, or has it switched off
/// once hit.
///
/// # Errors
///
/// Returns why there is no such line, or that the file can have no breakpoints.
fn insert(boxes: &SettingsBoxes, start: Option<BoxStart>, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    let target = BreakpointTarget::of(arguments, &boxes.documents, app)?;
    let inserted = boxes.clone();
    find_statement(target, &boxes.documents, app, move |found, found_app| {
        let id = inserted.service.update(found_app, |service, context| service.set(&found.path, found.statement, context));
        let outcome = if let Some(start) = start { inserted.open(id, start, found_app) } else { make_temporary(&inserted, id, found_app) };
        // The command has ended long ago, so nobody else says it.
        if let Err(message) = outcome {
            StatusMessage::set(found_app, message);
        }
    })
}

/// Has the breakpoint `id` switched off once hit, with the command for that, which an agent may not run for every breakpoint (BREAKPOINT-088).
///
/// # Errors
///
/// Returns what the command said when it changed nothing.
fn make_temporary(boxes: &SettingsBoxes, id: BreakpointId, app: &mut App) -> Result<(), String> {
    let place = boxes.service.read(app).get(id).map_or_default(RowArgument::arguments_for_breakpoint);
    match CommandDispatcher::run(SET_ONCE_HIT, &place.with(ON.name, "true"), app) {
        CommandOutcome::Failed { message } | CommandOutcome::NotImplemented { message } => Err(message),
        CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } | CommandOutcome::Unknown => Ok(()),
    }
}

/// Registers the commands, which open their boxes in `boxes`.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_inserting(app: &mut App, boxes: &SettingsBoxes) -> Result<(), RegistrationError> {
    for (id, label, icon, start) in INSERTING {
        let inserting = boxes.clone();
        let handler = Rc::new(move |arguments: &CommandArguments, run_app: &mut App| insert(&inserting, start, arguments, run_app));
        let mut command = Command::new(id, label).with_icon(icon).with_parameters(PLACE_PARAMETERS);
        if let Some((_, shortcut)) = SHORTCUTS.iter().find(|(with_shortcut, _)| *with_shortcut == id) {
            command = command.with_shortcut(shortcut).with_shortcut_context(EDITOR_KEY_CONTEXT);
        }
        CommandDispatcher::register(app, command, Some(handler))?;
    }
    Ok(())
}
