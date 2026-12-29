//! The commands of the dialog Quick Watch (VARIABLES-124, VARIABLES-136). All of them work without a window.

use std::rc::Rc;

use gpui::{App, Entity};
use rustide_commands::{Command, CommandArguments, CommandError, CommandId, CommandOutcome, CommandParameter};
use rustide_user_interface::{CommandDispatcher, CommandHandler, DebugPhase, DebugService, StatusMessage, show_tool_window};

use crate::{
    editor_watch::{use_watched_text, watched_text},
    variables_service::VariablesService,
    variables_window::VariablesWindow,
    watch_commands::{EXPRESSION, READS_PROGRAM, RUNS_PROGRAM, expression_argument, parameter},
};

/// Opens the dialog.
pub(crate) const QUICK_WATCH: CommandId = CommandId::new("debug.quick-watch");

/// Puts a text into its box.
pub(crate) const SET_EXPRESSION: CommandId = CommandId::new("quick-watch.set-expression");

/// Evaluates what is in the box.
pub(crate) const EVALUATE: CommandId = CommandId::new("quick-watch.evaluate");

/// Adds what is in the box to Watch 1.
pub(crate) const ADD_WATCH: CommandId = CommandId::new("quick-watch.add-watch");

/// Closes the dialog.
pub(crate) const CLOSE: CommandId = CommandId::new("quick-watch.close");

/// The input of [`QUICK_WATCH`].
const START_PARAMETERS: &[CommandParameter] =
    &[parameter("expression", "What stands in the box at first. Without it, what is selected in the editor, or the expression at the caret.")];

/// Registers the commands. They act on `service`, whose rows for the dialog `list` shows.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_quick_watch_commands(app: &mut App, service: &Entity<VariablesService>, list: &Entity<VariablesWindow>) -> Result<(), CommandError> {
    let (opening, shown) = (service.clone(), list.clone());
    let open: CommandHandler = Rc::new(move |arguments, handler_app| open_with(&opening, &shown, arguments, handler_app));
    let open_command = Command::new(QUICK_WATCH, "Quick Watch...").with_icon("quick-watch").with_shortcut("Ctrl+D, Q");
    CommandDispatcher::register(app, open_command.with_parameters(START_PARAMETERS).with_agent_access(RUNS_PROGRAM), Some(open))?;
    CommandDispatcher::set_enablement(app, QUICK_WATCH, Rc::new(|enabled_app| DebugService::phase(enabled_app) == DebugPhase::Paused));
    let setting = service.clone();
    let set: CommandHandler =
        Rc::new(move |arguments, handler_app| setting.update(handler_app, |this, context| this.set_quick_expression(expression_argument(arguments)?, context)));
    let set_command = Command::new(SET_EXPRESSION, "Set Expression of Quick Watch").with_parameters(&[EXPRESSION]).with_agent_access(RUNS_PROGRAM);
    CommandDispatcher::register(app, set_command, Some(set))?;
    let evaluating = service.clone();
    let evaluate: CommandHandler = Rc::new(move |_, handler_app| evaluating.update(handler_app, VariablesService::evaluate_quickly));
    CommandDispatcher::register(app, Command::new(EVALUATE, "Reevaluate").with_agent_access(RUNS_PROGRAM), Some(evaluate))?;
    let adding = service.clone();
    let add: CommandHandler = Rc::new(move |_, handler_app| {
        let (docking, number) = adding.update(handler_app, |this, context| {
            let number = this.add_quick_watch(context)?;
            Ok::<_, String>((this.watches.services.as_ref().map(|services| services.docking.clone()), number))
        })?;
        // The windows are shown while nothing of theirs is being changed.
        docking.map_or(Ok(()), |docking| show_tool_window(&docking, number.tool_window(), handler_app))
    });
    CommandDispatcher::register(app, Command::new(ADD_WATCH, "Add Quick Watch to Watch 1").with_agent_access(RUNS_PROGRAM), Some(add))?;
    let closing = service.clone();
    let close: CommandHandler = Rc::new(move |_, handler_app| {
        closing.update(handler_app, |this, context| {
            this.use_quick_watch(context)?;
            this.close_quick_watch(context);
            Ok(())
        })
    });
    CommandDispatcher::register(app, Command::new(CLOSE, "Close Quick Watch").with_agent_access(READS_PROGRAM), Some(close))
}

/// Opens the dialog of `service` with the expression that `arguments` have, or else with what is at hand in the text with the keyboard. The syntax of that is
/// looked at in the background, and what goes wrong from then on is told in the status bar.
///
/// # Errors
///
/// Returns why it does not open, or that an agent may not use the file with the text.
fn open_with(service: &Entity<VariablesService>, list: &Entity<VariablesWindow>, arguments: &CommandArguments, app: &mut App) -> Result<(), String> {
    service.read(app).check_can_open_quick_watch(app)?;
    let (opening, shown) = (service.clone(), list.clone());
    let open = move |text: &str, open_app: &mut App| opening.update(open_app, |this, context| this.open_quick_watch(text, &shown, context));
    if let Some(expression) = arguments.get("expression") {
        return open(expression, app);
    }
    let Some(watched) = watched_text(service, app)? else { return open("", app) };
    let origin = CommandDispatcher::origin(app);
    let open_later = move |text: &str, later_app: &mut App| CommandDispatcher::run_for(later_app, origin, |origin_app| open(text, origin_app));
    use_watched_text(watched, open_later, app)
}

/// Runs `command` with `arguments`, as a control of the dialog does. The status bar says why when nothing happens.
pub(crate) fn run(command: CommandId, arguments: &CommandArguments, app: &mut App) {
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "quick watch");
    if let CommandOutcome::Failed { message } = outcome {
        StatusMessage::set(app, message);
    }
}
