//! The commands of the window (DEBUGRUN-115). All of them work without a window, and none needs a permission. The number of a frame is not declared as
//! required: a command that misses it refuses with its own message, so that a tool which an agent calls without it answers as the command does.

use std::rc::Rc;

use gpui::{App, Context, Entity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind};
use rustide_user_interface::{CommandDispatcher, CommandHandler, SettingsRegistry, register_column_commands};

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
/// Toolbar: Show External Code.
pub(crate) const SHOW_EXTERNAL_CODE: CommandId = CommandId::new("call-stack.show-external-code");
/// Toolbar: the search box (stage 3).
pub(crate) const SEARCH: CommandId = CommandId::new("call-stack.search");
/// Toolbar: the previous match (stage 3).
pub(crate) const FIND_PREVIOUS: CommandId = CommandId::new("call-stack.find-previous");
/// Toolbar: the next match (stage 3).
pub(crate) const FIND_NEXT: CommandId = CommandId::new("call-stack.find-next");
/// Toolbar: View all Threads (stage 3).
pub(crate) const VIEW_ALL_THREADS: CommandId = CommandId::new("call-stack.view-all-threads");

/// The input of the commands for a frame.
const FRAME_PARAMETERS: &[CommandParameter] = &[CommandParameter {
    name: "frame",
    description: "The number of the frame, as the state debug.call-stack has it; the newest is 1. It has to be given.",
    kind: ParameterKind::Text,
    is_required: false,
}];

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
    let set_current = acting(service, |this, number, context| this.set_current(number, context));
    CommandDispatcher::register(app, Command::new(SET_CURRENT_FRAME, "Set Current Frame").with_parameters(FRAME_PARAMETERS), Some(set_current))?;
    let select = acting(service, CallStackService::select);
    CommandDispatcher::register(app, Command::new(SELECT_ROW, "Select Frame").with_parameters(FRAME_PARAMETERS), Some(select))?;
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

/// Returns a handler that does `work` on `service` with the number of a frame that the arguments give.
fn acting(
    service: &Entity<CallStackService>,
    work: impl Fn(&mut CallStackService, &str, &mut Context<'_, CallStackService>) -> Result<(), String> + 'static,
) -> CommandHandler {
    let acted_on = service.clone();
    Rc::new(move |arguments: &CommandArguments, handler_app: &mut App| {
        let number = arguments.get("frame").ok_or_else(|| "The argument frame is missing.".to_owned())?;
        acted_on.update(handler_app, |this, context| work(this, number, context))
    })
}
