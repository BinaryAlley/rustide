//! The commands that change and evaluate the watches (VARIABLES-124). All of them work without a window. As with the other commands of the windows, no argument
//! is declared as required: a command that misses one refuses with its own message.

use std::rc::Rc;

use gpui::{App, Context, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind, PermissionNeed};
use rustide_user_interface::{CommandDispatcher, CommandHandler, READ_PROGRAM_OUTPUT, RUN_PROGRAMS};

use crate::{variables_service::VariablesService, watch_number::WatchNumber, window_commands::row_argument};

/// Adds a watch.
const ADD: CommandId = CommandId::new("watch.add");
/// Gives a watch another expression.
const CHANGE: CommandId = CommandId::new("watch.change");
/// Evaluates a watch again.
pub(crate) const EVALUATE: CommandId = CommandId::new("watch.evaluate");
/// Moves a watch.
const MOVE: CommandId = CommandId::new("watch.move");
/// Removes watches.
const REMOVE: CommandId = CommandId::new("watch.remove");

/// What an agent needs for a command that has an expression evaluated, which runs code of the program (VARIABLES-121).
const RUNS_PROGRAM: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);

/// What an agent needs for a command that only changes the list, and tells by whether it is done what is in it (VARIABLES-121).
const READS_PROGRAM: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]);

/// The argument that names a window.
const WINDOW: CommandParameter = parameter("window", "The window: watch-1, watch-2, watch-3 or watch-4. Without it, the Watch that was used last.");

/// The argument that names a watch.
const ROW: CommandParameter = parameter("row", "The id of the row of a watch, as the state debug.watch-1 has it. It has to be given.");

/// The argument that names the watch to remove.
const ROW_TO_REMOVE: CommandParameter = parameter("row", "The id of the row of a watch, as the state debug.watch-1 has it. Without it, all selected ones.");

/// The argument that names the watch before which another one comes.
const BEFORE: CommandParameter = parameter("before", "The id of the row of the watch before which it comes. Without it, it comes to the end.");

/// The argument with an expression.
const EXPRESSION: CommandParameter = parameter("expression", "The expression, in one line of at most 4,096 characters. It has to be given.");

/// Returns the argument `name`, a text that `description` explains.
const fn parameter(name: &'static str, description: &'static str) -> CommandParameter {
    CommandParameter { name, description, kind: ParameterKind::Text, is_required: false }
}

/// Registers the commands. They act on `service`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_watch_commands(app: &mut App, service: &Entity<VariablesService>) -> Result<(), CommandError> {
    let add = acting(service, |this, number, arguments, context| this.add_watch(number, expression_argument(arguments)?, arguments.get("before"), context));
    let add_command = Command::new(ADD, "Add Expression to Watch").with_parameters(&[EXPRESSION, BEFORE, WINDOW]).with_agent_access(RUNS_PROGRAM);
    CommandDispatcher::register(app, add_command, Some(add))?;
    let change =
        acting(service, |this, number, arguments, context| this.change_watch(number, row_argument(arguments)?, expression_argument(arguments)?, context));
    let change_command = Command::new(CHANGE, "Change Watched Expression").with_parameters(&[ROW, EXPRESSION, WINDOW]).with_agent_access(RUNS_PROGRAM);
    CommandDispatcher::register(app, change_command, Some(change))?;
    let evaluate = acting(service, |this, number, arguments, context| this.request_watch(number, row_argument(arguments)?, context));
    let evaluate_command = Command::new(EVALUATE, "Evaluate Watch Again").with_parameters(&[ROW, WINDOW]).with_agent_access(RUNS_PROGRAM);
    CommandDispatcher::register(app, evaluate_command, Some(evaluate))?;
    let move_to = acting(service, |this, number, arguments, context| this.move_watch(number, row_argument(arguments)?, arguments.get("before"), context));
    let move_command = Command::new(MOVE, "Move Watch").with_parameters(&[ROW, BEFORE, WINDOW]).with_agent_access(READS_PROGRAM);
    CommandDispatcher::register(app, move_command, Some(move_to))?;
    let remove = acting(service, |this, number, arguments, context| this.remove_watches(number, arguments.get("row"), context));
    let remove_command = Command::new(REMOVE, "Remove Watch").with_parameters(&[ROW_TO_REMOVE, WINDOW]).with_agent_access(READS_PROGRAM);
    CommandDispatcher::register(app, remove_command, Some(remove))
}

/// Returns a handler that does `work` on `service` with the Watch that the arguments name and the arguments.
fn acting(
    service: &Entity<VariablesService>,
    work: impl Fn(&mut VariablesService, WatchNumber, &CommandArguments, &mut Context<'_, VariablesService>) -> Result<(), String> + 'static,
) -> CommandHandler {
    let acted_on = service.clone();
    Rc::new(move |arguments, handler_app| {
        acted_on.update(handler_app, |this, context| {
            let number = match arguments.get("window") {
                Some(name) => WatchNumber::from_name(name).ok_or_else(|| format!("window must be watch-1, watch-2, watch-3 or watch-4, not \"{name}\"."))?,
                None => this.last_used_watch(),
            };
            work(this, number, arguments, context)
        })
    })
}

/// Returns the expression that the arguments have.
///
/// # Errors
///
/// Returns that none is given.
fn expression_argument(arguments: &CommandArguments) -> Result<&str, String> {
    arguments.get("expression").ok_or_else(|| "The argument expression is missing.".to_owned())
}
