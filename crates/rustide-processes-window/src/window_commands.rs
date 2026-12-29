//! The commands of the window (PROCESSES-020) and its context menu (PROCESSES-012). All of them work without a window.

use std::rc::Rc;

use gpui::{App, Context, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, MenuItem, ParameterKind, PermissionNeed};
use rustide_user_interface::{
    ColumnSorting, CommandDispatcher, CommandHandler, DETACHING_OBSTACLE, DebugService, READ_PROGRAM_OUTPUT, RUN_PROGRAMS, SelectionChange, SortDirection,
    register_column_commands,
};

use crate::{
    process_column::{ProcessColumn, arranged_columns},
    processes_service::ProcessesService,
};

/// Shows the window.
const SHOW_PROCESSES: CommandId = CommandId::new("view.processes");
/// Makes a debugged program the current one. The feature that starts programs brings it (DEBUGRUN-163).
pub(crate) const CHOOSE_PROGRAM: CommandId = CommandId::new("debug.choose-program");
/// Selects the row of a process.
pub(crate) const SELECT_ROW: CommandId = CommandId::new("processes.select-row");
/// Sorts the rows.
pub(crate) const SORT: CommandId = CommandId::new("processes.sort");
/// Context menu: Copy.
const COPY: CommandId = CommandId::new("processes.copy");
/// Context menu: Select All.
const SELECT_ALL: CommandId = CommandId::new("processes.select-all");
/// Toolbar and context menu: Detach Process, which does nothing yet (DEBUGRUN-161).
pub(crate) const DETACH: CommandId = CommandId::new("processes.detach");
/// Toolbar and context menu: Terminate Process.
pub(crate) const TERMINATE: CommandId = CommandId::new("processes.terminate");
/// Context menu: Detach when debugging stopped, which does nothing yet.
const DETACH_WHEN_STOPPED: CommandId = CommandId::new("processes.detach-when-stopped");
/// Toolbar and context menu: Attach to Process..., the command of the Debug menu, which does nothing yet.
pub(crate) const ATTACH: CommandId = CommandId::new("debug.attach-to-process");

/// The key context of the window, where the shortcuts for its rows work.
pub(crate) const PROCESSES_KEY_CONTEXT: &str = "Processes";

/// What an agent needs to act on programs.
const RUNS_PROGRAMS: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);

/// The inputs of [`SELECT_ROW`].
const SELECT_PARAMETERS: &[CommandParameter] = &[
    text_parameter("processId", "The number of the program's process, as the state debug.programs lists it. It has to be given."),
    text_parameter(
        "selection",
        "What happens to the rows selected before: only selects this row alone, toggle turns this one around, range selects all up to it. Without it, only.",
    ),
];

/// The inputs of [`SORT`].
const SORT_PARAMETERS: &[CommandParameter] = &[
    text_parameter("column", "The column to sort by: mark, name, id, path, state, debugging or connection. It stays as it is when this is left out."),
    text_parameter("direction", "up, down, or none for the order in which the programs were started. Without it, the direction stays, and is up at first."),
];

/// Returns an input that is text and may be left out.
const fn text_parameter(name: &'static str, description: &'static str) -> CommandParameter {
    CommandParameter { name, description, kind: ParameterKind::Text, is_required: false }
}

/// Returns the command that shows the window.
pub(crate) const fn show_command() -> Command {
    Command::new(SHOW_PROCESSES, "Processes").with_icon("processes").with_shortcut("Ctrl+D, P")
}

/// Registers the commands of the window but the one that shows it. They act on `service`.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_commands(app: &mut App, service: &Entity<ProcessesService>) -> Result<(), CommandError> {
    register_list_commands(app, service)?;
    let copy_command = Command::new(COPY, "Copy")
        .with_icon("copy")
        .with_shortcut("Ctrl+C")
        .with_shortcut_context(PROCESSES_KEY_CONTEXT)
        .with_agent_access(AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]));
    CommandDispatcher::register(app, copy_command, Some(acting(service, |this, _, context| this.copy(context))))?;
    let terminate = Command::new(TERMINATE, "Terminate Process").with_icon("terminate-process").with_agent_access(RUNS_PROGRAMS);
    let ask = acting(service, |this, _, context| this.ask_for_selected(DebugService::terminate_program, context));
    CommandDispatcher::register(app, terminate, Some(ask))?;
    for id in [COPY, TERMINATE] {
        let read = service.clone();
        CommandDispatcher::set_enablement(app, id, Rc::new(move |enabled_app| read.read(enabled_app).has_selected()));
    }
    let detach = Command::new(DETACH, "Detach Process").with_icon("detach-all").with_agent_access(RUNS_PROGRAMS);
    CommandDispatcher::register(app, detach.not_implemented().with_obstacle(DETACHING_OBSTACLE), None)?;
    let later = Command::new(DETACH_WHEN_STOPPED, "Detach when debugging stopped").with_agent_access(RUNS_PROGRAMS);
    CommandDispatcher::register(app, later.not_implemented(), None)?;
    register_column_commands(app, arranged_columns(), |_| {})
}

/// Registers the commands that select and sort rows (PROCESSES-006, PROCESSES-010).
fn register_list_commands(app: &mut App, service: &Entity<ProcessesService>) -> Result<(), CommandError> {
    let select = acting(service, |this, arguments, context| {
        let change = match arguments.get("selection") {
            Some(name) => SelectionChange::from_name(name).ok_or_else(|| format!("selection must be only, toggle or range, not \"{name}\"."))?,
            None => SelectionChange::Only,
        };
        this.select(process_argument(arguments)?, change, context)
    });
    CommandDispatcher::register(app, Command::new(SELECT_ROW, "Select Process").with_parameters(SELECT_PARAMETERS), Some(select))?;
    let select_all = acting(service, |this, _, context| {
        this.select_all(context);
        Ok(())
    });
    let select_all_command =
        Command::new(SELECT_ALL, "Select All").with_icon("select-all").with_shortcut("Ctrl+A").with_shortcut_context(PROCESSES_KEY_CONTEXT);
    CommandDispatcher::register(app, select_all_command, Some(select_all))?;
    let sort = acting(service, |this, arguments, context| {
        let sorting = sorting_of(arguments, this.sorting())?;
        this.sort(sorting, context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SORT, "Sort Processes").with_parameters(SORT_PARAMETERS), Some(sort))
}

/// Returns the context menu of a row (PROCESSES-012).
pub(crate) fn context_menu() -> Vec<MenuItem> {
    vec![
        MenuItem::Command(COPY),
        MenuItem::Command(SELECT_ALL),
        MenuItem::Separator,
        MenuItem::Command(DETACH),
        MenuItem::Command(TERMINATE),
        MenuItem::Separator,
        MenuItem::Command(DETACH_WHEN_STOPPED),
        MenuItem::Separator,
        MenuItem::Command(ATTACH),
    ]
}

/// Returns a handler that does `work` on `service` with the arguments.
fn acting(
    service: &Entity<ProcessesService>,
    work: impl Fn(&mut ProcessesService, &CommandArguments, &mut Context<'_, ProcessesService>) -> Result<(), String> + 'static,
) -> CommandHandler {
    let acted_on = service.clone();
    Rc::new(move |arguments, handler_app| acted_on.update(handler_app, |this, context| work(this, arguments, context)))
}

/// Returns the number of the process that the arguments name.
///
/// # Errors
///
/// Returns that none is given, or that it is no number.
fn process_argument(arguments: &CommandArguments) -> Result<u32, String> {
    let text = arguments.get("processId").ok_or("The argument processId is missing.")?;
    text.parse::<u32>().map_err(|_| format!("processId must be the number of a process, not \"{text}\"."))
}

/// Returns the sorting that `arguments` ask for while the rows are sorted by `current`.
///
/// # Errors
///
/// Returns that there is no such column or direction, or that nothing is given to sort by.
fn sorting_of(arguments: &CommandArguments, current: Option<ColumnSorting>) -> Result<Option<ColumnSorting>, String> {
    let named = |id: &str| ProcessColumn::from_id(id).map(ProcessColumn::id).ok_or_else(|| format!("The window Processes has no column \"{id}\"."));
    let column = arguments.get("column").map(named).transpose()?;
    let direction = match arguments.get("direction") {
        Some("none") => return Ok(None),
        Some(name) => Some(SortDirection::from_name(name).ok_or_else(|| format!("direction must be up, down or none, not \"{name}\"."))?),
        None => None,
    };
    if column.is_none() && direction.is_none() {
        return Err("Give a column, a direction or both.".to_owned());
    }
    let column = column.or_else(|| current.map(|sorting| sorting.column)).ok_or("The rows are not sorted: give the column to sort by.")?;
    let direction = direction.or_else(|| current.map(|sorting| sorting.direction)).unwrap_or(SortDirection::Up);
    Ok(Some(ColumnSorting { column, direction }))
}
