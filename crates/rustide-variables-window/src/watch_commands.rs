//! The commands that change and evaluate the watches (VARIABLES-124). All of them work without a window. As with the other commands of the windows, no argument
//! is declared as required: a command that misses one refuses with its own message.

use std::rc::Rc;

use gpui::{App, Context, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, ParameterKind, PermissionNeed};
use rustide_editor::CompletionOpening;
use rustide_editor_view::{CompletedInput as _, register_completion_host};
use rustide_language::CompletionTrigger;
use rustide_user_interface::{CommandDispatcher, CommandHandler, READ_PROGRAM_OUTPUT, READ_THE_CLIPBOARD, RUN_PROGRAMS};

use crate::{
    editor_watch::register_editor_command,
    expression_box::BOX_KEY_CONTEXT,
    variables_service::VariablesService,
    variables_window_kind::VariablesWindowKind,
    watch_changes::LinesSource,
    watch_holder::WatchHolder,
    watch_number::WatchNumber,
    window_commands::{COPY, SELECT_ALL, WINDOW_PARAMETERS, acting as acting_on_any, row_argument, window_argument},
};

/// Adds a watch.
const ADD: CommandId = CommandId::new("watch.add");
/// Gives a watch another expression.
const CHANGE: CommandId = CommandId::new("watch.change");
/// Opens the text box of a watch.
pub(crate) const EDIT: CommandId = CommandId::new("watch.edit");
/// Does what Enter does in that box.
pub(crate) const APPLY_EDIT: CommandId = CommandId::new("watch.apply-edit");
/// Does what Esc does in that box.
pub(crate) const CANCEL_EDIT: CommandId = CommandId::new("watch.cancel-edit");
/// Finishes the word at the caret of the box of an expression, or opens the list.
pub(crate) const COMPLETE_WORD: CommandId = CommandId::new("watch.complete-word");
/// Opens the list of every name there.
pub(crate) const LIST_MEMBERS: CommandId = CommandId::new("watch.list-members");
/// Evaluates a watch again.
pub(crate) const EVALUATE: CommandId = CommandId::new("watch.evaluate");
/// Moves a watch.
pub(crate) const MOVE: CommandId = CommandId::new("watch.move");
/// Removes watches.
pub(crate) const REMOVE: CommandId = CommandId::new("watch.remove");
/// Removes all watches.
pub(crate) const CLEAR: CommandId = CommandId::new("watch.clear");
/// Adds the lines of a text, such as one that was dropped.
pub(crate) const ADD_TEXT: CommandId = CommandId::new("watch.add-text");
/// Adds what is on the clipboard.
pub(crate) const PASTE: CommandId = CommandId::new("watch.paste");

/// The key context of the four windows, where the shortcuts for watches work. It stands beside that of all windows with variables.
pub(crate) const WATCH_KEY_CONTEXT: &str = "Watch";

/// What the rows of the Edit menu do in the four windows (VARIABLES-124).
pub(crate) const EDIT_MENU_COMMANDS: &[(CommandId, CommandId)] = &[
    (CommandId::new("edit.copy"), COPY),
    (CommandId::new("edit.paste"), PASTE),
    (CommandId::new("edit.delete"), REMOVE),
    (CommandId::new("edit.select-all"), SELECT_ALL),
];

/// What an agent needs for a command that has an expression evaluated, which runs code of the program (VARIABLES-121).
pub(crate) const RUNS_PROGRAM: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);

/// What an agent needs for a command that only changes the list, and tells by whether it is done what is in it (VARIABLES-121).
pub(crate) const READS_PROGRAM: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]);

/// What an agent needs to open a text box, whose text can be evaluated then by a person who presses Enter.
const RUNS_AND_READS_PROGRAM: AgentAccess =
    AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&READ_PROGRAM_OUTPUT), PermissionNeed::Always(&RUN_PROGRAMS)]);

/// What an agent needs to have what is on the clipboard evaluated.
const RUNS_CLIPBOARD: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS), PermissionNeed::Always(&READ_THE_CLIPBOARD)]);

/// Why the completion list is no agent's (VARIABLES-137).
const LIST_IS_THE_USERS: AgentAccess =
    AgentAccess::UserOnly { reason: "Only the user can work with the completion list of an expression. An agent gives a whole expression to watch.add." };

/// Why there is no completion list without such a box.
const NO_EXPRESSION: &str = "No text box of an expression is open in this window.";

/// The argument that names a window.
const WINDOW: CommandParameter = parameter("window", "The window: watch-1, watch-2, watch-3 or watch-4. Without it, the Watch that was used last.");

/// The argument that names a window or the dialog.
const WINDOW_OR_DIALOG: CommandParameter =
    parameter("window", "The window: watch-1, watch-2, watch-3 or watch-4, or quick-watch for the dialog. Without it, the Watch that was used last.");

/// The argument that names a watch.
const ROW: CommandParameter = parameter("row", "The id of the row of a watch, as the state debug.watch-1 has it. It has to be given.");

/// The argument that names the watch to remove.
const ROW_TO_REMOVE: CommandParameter = parameter("row", "The id of the row of a watch, as the state debug.watch-1 has it. Without it, all selected ones.");

/// The argument that names the row whose text box opens.
const ROW_TO_EDIT: CommandParameter =
    parameter("row", "The id of the row of a watch, as the state debug.watch-1 has it, or new for the empty row. Without it, the selected one.");

/// The argument with what stands in the text box at first.
const TEXT: CommandParameter = parameter("text", "What stands in the text box, with the caret at its end. Without it, the whole expression, selected.");

/// The argument that names the watch before which another one comes.
const BEFORE: CommandParameter = parameter("before", "The id of the row of the watch before which it comes. Without it, it comes to the end.");

/// The argument with an expression.
pub(crate) const EXPRESSION: CommandParameter = parameter("expression", "The expression, in one line of at most 4,096 characters. It has to be given.");

/// The argument with several expressions.
const LINES: CommandParameter =
    parameter("text", "The expressions, each in a line of its own: at most 100 of at most 4,096 characters. Empty lines do not count. It has to be given.");

/// Returns the argument `name`, a text that `description` explains.
pub(crate) const fn parameter(name: &'static str, description: &'static str) -> CommandParameter {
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
    let requested = service.clone();
    let evaluate: CommandHandler = Rc::new(move |arguments, handler_app| {
        requested.update(handler_app, |this, context| {
            let is_in_dialog = arguments.get("window") == Some(VariablesWindowKind::QuickWatch.name());
            let holder = if is_in_dialog { WatchHolder::QuickWatch } else { watch_argument(this, arguments)?.into() };
            this.request_watch(holder, row_argument(arguments)?, context)
        })
    });
    let evaluate_command = Command::new(EVALUATE, "Evaluate Watch Again").with_parameters(&[ROW, WINDOW_OR_DIALOG]).with_agent_access(RUNS_PROGRAM);
    CommandDispatcher::register(app, evaluate_command, Some(evaluate))?;
    let move_to = acting(service, |this, number, arguments, context| this.move_watch(number, row_argument(arguments)?, arguments.get("before"), context));
    let move_command = Command::new(MOVE, "Move Watch").with_parameters(&[ROW, BEFORE, WINDOW]).with_agent_access(READS_PROGRAM);
    CommandDispatcher::register(app, move_command, Some(move_to))?;
    let remove = acting(service, |this, number, arguments, context| this.remove_watches(number, arguments.get("row"), context));
    let remove_command = Command::new(REMOVE, "Remove Watch").with_parameters(&[ROW_TO_REMOVE, WINDOW]).with_agent_access(READS_PROGRAM);
    CommandDispatcher::register(app, in_watch(remove_command, "Del"), Some(remove))?;
    let clear = acting(service, |this, number, _, context| this.clear_watches(number, context));
    let clear_command = Command::new(CLEAR, "Clear All Watches").with_parameters(&[WINDOW]).with_agent_access(READS_PROGRAM);
    CommandDispatcher::register(app, clear_command, Some(clear))?;
    let paste = acting(service, |this, number, _, context| this.paste_watches(number, context));
    let paste_command = Command::new(PASTE, "Paste into Watch").with_icon("paste").with_parameters(&[WINDOW]).with_agent_access(RUNS_CLIPBOARD);
    CommandDispatcher::register(app, in_watch(paste_command, "Ctrl+V"), Some(paste))?;
    let add_text = acting(service, |this, number, arguments, context| {
        let text = arguments.get("text").ok_or("The argument text is missing.")?;
        this.add_lines(number, text, LinesSource::Given, context)
    });
    let add_text_command = Command::new(ADD_TEXT, "Add Lines to Watch").with_parameters(&[LINES, WINDOW]).with_agent_access(RUNS_PROGRAM);
    CommandDispatcher::register(app, add_text_command, Some(add_text))?;
    register_editor_command(app, service)?;
    register_box_commands(app, service)
}

/// Registers the commands of the text box in a row (VARIABLES-131).
fn register_box_commands(app: &mut App, service: &Entity<VariablesService>) -> Result<(), CommandError> {
    let edit = acting(service, |this, number, arguments, context| this.edit_watch(number, arguments.get("row"), arguments.get("text"), context));
    let edit_command = Command::new(EDIT, "Edit Watch").with_parameters(&[ROW_TO_EDIT, TEXT, WINDOW]).with_agent_access(RUNS_AND_READS_PROGRAM);
    CommandDispatcher::register(app, in_watch(edit_command, "F2"), Some(edit))?;
    let apply = acting_on_any(service, |this, kind, _, context| this.apply_edit(kind, context));
    let apply_command = Command::new(APPLY_EDIT, "Apply Edited Watch or Value").with_parameters(WINDOW_PARAMETERS).with_agent_access(RUNS_PROGRAM);
    CommandDispatcher::register(app, apply_command, Some(apply))?;
    let cancel = acting_on_any(service, |this, kind, _, context| this.cancel_edit(kind, context));
    let cancel_command = Command::new(CANCEL_EDIT, "Cancel Editing of Watch or Value").with_parameters(WINDOW_PARAMETERS).with_agent_access(READS_PROGRAM);
    CommandDispatcher::register(app, cancel_command, Some(cancel))?;
    register_completion_commands(app, service)
}

/// Registers the commands that ask for a completion list in the box of an expression, and has the commands of the open list work there (VARIABLES-137).
///
/// The box asks the service where the program is paused, so nothing here runs while the service is being changed.
fn register_completion_commands(app: &mut App, service: &Entity<VariablesService>) -> Result<(), CommandError> {
    let commands = [
        (COMPLETE_WORD, "Complete Word in Expression", "Ctrl+Space", CompletionOpening::CompleteWord),
        (LIST_MEMBERS, "List Members in Expression", "Ctrl+J", CompletionOpening::ListMembers),
    ];
    for (id, label, shortcut, opening) in commands {
        let command = Command::new(id, label).with_parameters(WINDOW_PARAMETERS).with_shortcut(shortcut).with_shortcut_context(BOX_KEY_CONTEXT);
        let asked = service.clone();
        let handler: CommandHandler = Rc::new(move |arguments, handler_app| {
            let this = asked.read(handler_app);
            let expression = this.expression_box(window_argument(this, arguments)?).cloned().ok_or(NO_EXPRESSION)?;
            expression.update(handler_app, |open, context| open.ask_for_completion(CompletionTrigger::Invoked, opening, context))
        });
        CommandDispatcher::register(app, command.with_agent_access(LIST_IS_THE_USERS), Some(handler))?;
    }
    let hosting = service.clone();
    let host = move |action, arguments: &CommandArguments, host_app: &mut App| {
        let expression = hosting.read(host_app).box_with_list(host_app)?;
        expression.update(host_app, |open, context| open.run_completion_action(action, arguments, context))
    };
    register_completion_host(app, Rc::new(host));
    Ok(())
}

/// Returns `command` with `shortcut`, which works in the four windows and goes before others of the same keys there.
const fn in_watch(command: Command, shortcut: &'static str) -> Command {
    command.with_shortcut(shortcut).with_shortcut_context(WATCH_KEY_CONTEXT).with_preferred_context(WATCH_KEY_CONTEXT)
}

/// Returns a handler that does `work` on `service` with the Watch that the arguments name and the arguments.
fn acting(
    service: &Entity<VariablesService>,
    work: impl Fn(&mut VariablesService, WatchNumber, &CommandArguments, &mut Context<'_, VariablesService>) -> Result<(), String> + 'static,
) -> CommandHandler {
    let acted_on = service.clone();
    Rc::new(move |arguments, handler_app| {
        acted_on.update(handler_app, |this, context| {
            let number = watch_argument(this, arguments)?;
            work(this, number, arguments, context)
        })
    })
}

/// Returns the Watch that the arguments name, or the one of `service` that was used last.
///
/// # Errors
///
/// Returns that there is no such window.
fn watch_argument(service: &VariablesService, arguments: &CommandArguments) -> Result<WatchNumber, String> {
    arguments.get("window").map_or_else(
        || Ok(service.last_used_watch()),
        |name| WatchNumber::from_name(name).ok_or_else(|| format!("window must be watch-1, watch-2, watch-3 or watch-4, not \"{name}\".")),
    )
}

/// Returns the expression that the arguments have.
///
/// # Errors
///
/// Returns that none is given.
pub(crate) fn expression_argument(arguments: &CommandArguments) -> Result<&str, String> {
    arguments.get("expression").ok_or_else(|| "The argument expression is missing.".to_owned())
}
