//! The commands of the window (DEBUGRUN-115) and its context menu (DEBUGRUN-118). All of them work without a window, and only the one that copies needs a
//! permission. The number of a frame is not declared as required: a command that misses it refuses with its own message, so that a tool which an agent calls
//! without it answers as the command does.

use std::rc::Rc;

use gpui::{App, Context, Entity};
use rustide_commands::{
    AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, MenuCommandRow, MenuItem, ParameterKind, PermissionNeed,
};
use rustide_user_interface::{CommandDispatcher, CommandHandler, READ_PROGRAM_OUTPUT, SelectionChange, SettingsRegistry, register_column_commands};

use crate::{
    call_column::arranged_columns,
    call_stack_service::{CallStackService, EXTERNAL_CODE},
};

/// Shows the window.
const SHOW_CALL_STACK: CommandId = CommandId::new("view.call-stack");
/// Makes a frame the current one.
pub(crate) const SET_CURRENT_FRAME: CommandId = CommandId::new("debug.set-current-frame");
/// Selects the row of a frame.
pub(crate) const SELECT_ROW: CommandId = CommandId::new("call-stack.select-row");
/// Context menu: Copy.
const COPY: CommandId = CommandId::new("call-stack.copy");
/// Context menu: Select All.
const SELECT_ALL: CommandId = CommandId::new("call-stack.select-all");
/// Context menu: Switch To Frame.
const SWITCH_TO_FRAME: CommandId = CommandId::new("call-stack.switch-to-frame");
/// Toolbar and context menu: Show External Code.
pub(crate) const SHOW_EXTERNAL_CODE: CommandId = CommandId::new("call-stack.show-external-code");
/// Toolbar: the search box (stage 3).
pub(crate) const SEARCH: CommandId = CommandId::new("call-stack.search");
/// Toolbar: the previous match (stage 3).
pub(crate) const FIND_PREVIOUS: CommandId = CommandId::new("call-stack.find-previous");
/// Toolbar: the next match (stage 3).
pub(crate) const FIND_NEXT: CommandId = CommandId::new("call-stack.find-next");
/// Toolbar: View all Threads (stage 3).
pub(crate) const VIEW_ALL_THREADS: CommandId = CommandId::new("call-stack.view-all-threads");

/// The key context of the window, where the shortcuts for its rows work.
pub(crate) const CALL_STACK_KEY_CONTEXT: &str = "CallStack";

/// The argument that names a frame.
const FRAME_PARAMETER: CommandParameter = CommandParameter {
    name: "frame",
    description: "The number of the frame, as the state debug.call-stack has it; the newest is 1. It has to be given.",
    kind: ParameterKind::Text,
    is_required: false,
};

/// The input of [`SET_CURRENT_FRAME`].
const FRAME_PARAMETERS: &[CommandParameter] = &[FRAME_PARAMETER];

/// The inputs of [`SELECT_ROW`].
const SELECT_PARAMETERS: &[CommandParameter] = &[
    FRAME_PARAMETER,
    CommandParameter {
        name: "selection",
        description: "What happens to the rows selected before: only selects this row alone, toggle turns this one around, range selects all up to it. Without it, only.",
        kind: ParameterKind::Text,
        is_required: false,
    },
];

/// Returns the command that shows the window.
pub(crate) const fn show_command() -> Command {
    Command::new(SHOW_CALL_STACK, "Call Stack").with_icon("call-stack").with_shortcut("Ctrl+D, C")
}

/// Registers the commands of the window but the one that shows it. They act on `service`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_commands(app: &mut App, service: &Entity<CallStackService>) -> Result<(), CommandError> {
    let set_current = acting(service, |this, arguments, context| this.set_current(frame_argument(arguments)?, context));
    CommandDispatcher::register(app, Command::new(SET_CURRENT_FRAME, "Set Current Frame").with_parameters(FRAME_PARAMETERS), Some(set_current))?;
    register_selection_commands(app, service)?;
    let toggle: CommandHandler = Rc::new(|_, handler_app| {
        let is_on = SettingsRegistry::get(handler_app, &EXTERNAL_CODE);
        SettingsRegistry::set(handler_app, &EXTERNAL_CODE, !is_on);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SHOW_EXTERNAL_CODE, "Show External Code").with_icon("external-code"), Some(toggle))?;
    for command in [
        Command::new(SEARCH, "Search Call Stack"),
        Command::new(FIND_PREVIOUS, "Previous Found Frame"),
        Command::new(FIND_NEXT, "Next Found Frame"),
        Command::new(VIEW_ALL_THREADS, "View all Threads"),
    ] {
        CommandDispatcher::register(app, command.not_implemented(), None)?;
    }
    register_column_commands(app, arranged_columns(), |_| {})
}

/// Registers the commands that select rows and those for the selected ones, which are disabled while there is nothing that they could act on (DEBUGRUN-114,
/// DEBUGRUN-118).
fn register_selection_commands(app: &mut App, service: &Entity<CallStackService>) -> Result<(), CommandError> {
    let select = acting(service, |this, arguments, context| {
        let change = match arguments.get("selection") {
            Some(name) => SelectionChange::from_name(name).ok_or_else(|| format!("selection must be only, toggle or range, not \"{name}\"."))?,
            None => SelectionChange::Only,
        };
        this.select(frame_argument(arguments)?, change, context)
    });
    CommandDispatcher::register(app, Command::new(SELECT_ROW, "Select Frame").with_parameters(SELECT_PARAMETERS), Some(select))?;
    let select_all = acting(service, |this, _, context| {
        this.select_all(context);
        Ok(())
    });
    let select_all_command =
        Command::new(SELECT_ALL, "Select All").with_icon("select-all").with_shortcut("Ctrl+A").with_shortcut_context(CALL_STACK_KEY_CONTEXT);
    CommandDispatcher::register(app, select_all_command, Some(select_all))?;
    let copy = acting(service, |this, _, context| this.copy(context));
    let copy_command = Command::new(COPY, "Copy")
        .with_icon("copy")
        .with_shortcut("Ctrl+C")
        .with_shortcut_context(CALL_STACK_KEY_CONTEXT)
        .with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]));
    CommandDispatcher::register(app, copy_command, Some(copy))?;
    let switch = acting(service, |this, _, context| this.switch_to_selected(context));
    CommandDispatcher::register(app, Command::new(SWITCH_TO_FRAME, "Switch To Frame"), Some(switch))?;
    let enablements: [(CommandId, IsEnabled); 2] = [(COPY, CallStackService::can_copy), (SWITCH_TO_FRAME, CallStackService::can_switch)];
    for (id, is_enabled) in enablements {
        let read = service.clone();
        CommandDispatcher::set_enablement(app, id, Rc::new(move |enabled_app| is_enabled(read.read(enabled_app), enabled_app)));
    }
    Ok(())
}

/// Tells whether a command can run now for whoever asks, by what the service has.
type IsEnabled = fn(&CallStackService, &App) -> bool;

/// Returns the context menu of the window as it is now, while it `shows_external_code` or not (DEBUGRUN-118).
pub(crate) fn context_menu(shows_external_code: bool) -> Vec<MenuItem> {
    vec![
        MenuItem::Command(COPY),
        MenuItem::Command(SELECT_ALL),
        MenuItem::Separator,
        MenuItem::Command(SWITCH_TO_FRAME),
        MenuItem::Separator,
        MenuItem::CommandRow(MenuCommandRow::new(SHOW_EXTERNAL_CODE).with_check_mark(shows_external_code)),
    ]
}

/// Returns a handler that does `work` on `service` with the arguments.
fn acting(
    service: &Entity<CallStackService>,
    work: impl Fn(&mut CallStackService, &CommandArguments, &mut Context<'_, CallStackService>) -> Result<(), String> + 'static,
) -> CommandHandler {
    let acted_on = service.clone();
    Rc::new(move |arguments, handler_app| acted_on.update(handler_app, |this, context| work(this, arguments, context)))
}

/// Returns the number of the frame that the arguments name.
///
/// # Errors
///
/// Returns that none is given.
fn frame_argument(arguments: &CommandArguments) -> Result<&str, String> {
    arguments.get("frame").ok_or_else(|| "The argument frame is missing.".to_owned())
}
