//! The commands of the Memory Profiler (MEMPROF-140). All of them work without a window. None of their arguments is declared as required: a command that misses
//! one refuses with its own message, so that a tool which an agent calls without it answers as the command does.

use std::rc::Rc;

use gpui::{App, Context, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandParameter, Guarded, MenuItem, ParameterKind, PermissionNeed};
use rustide_user_interface::{
    AgentPermissions, CommandDispatcher, CommandHandler, GroupPlace, MenuGroup, READ_PROGRAM_MEMORY, READ_PROGRAM_OUTPUT, RUN_PROGRAMS, RegistrationError,
    SortDirection, register_menu_group, share_argument,
};

use crate::{memory_analysis::MemoryAnalysis, memory_profiler_service::MemoryProfilerService};

/// Debug > Memory Profiler: shows the document (MEMPROF-004).
const SHOW_MEMORY_PROFILER: CommandId = CommandId::new("debug.memory-profiler");
/// The icon of the command and of the document (MEMPROF-002).
pub(crate) const PROFILER_ICON: &str = "memory-profiler";
/// The list of programs: begins a session (MEMPROF-011).
pub(crate) const ATTACH: CommandId = CommandId::new("memory-profiler.attach");
/// The list of programs: lists them once more.
pub(crate) const REFRESH_PROGRAMS: CommandId = CommandId::new("memory-profiler.refresh-programs");
/// The bar of the session: Detach (MEMPROF-020).
pub(crate) const DETACH: CommandId = CommandId::new("memory-profiler.detach");
/// The box above a table (MEMPROF-062).
pub(crate) const FILTER: CommandId = CommandId::new("memory-profiler.filter");
/// Sorts the table.
pub(crate) const SORT: CommandId = CommandId::new("memory-profiler.sort");
/// Selects a row of the table, or a box of What Holds It.
pub(crate) const SELECT_ROW: CommandId = CommandId::new("memory-profiler.select-row");

/// Moves the border between the snapshots and the view beside them (MEMPROF-003).
pub(crate) const MOVE_SPLITTER: CommandId = CommandId::new("memory-profiler.move-splitter");

/// Where the row stands in the Debug menu: behind the group about starting and attaching.
const MENU_PLACE: GroupPlace = GroupPlace::new(250);

/// What an agent needs to act on a program (MEMPROF-142).
pub(crate) const ACTS_ON_PROGRAMS: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);

/// What an agent needs for everything that shows, searches, chooses or names something of a program, because what comes of it tells what there is
/// (MEMPROF-147).
pub(crate) const READS_PROGRAMS: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&READ_PROGRAM_OUTPUT)]);

/// What an agent needs for what comes from the texts and values in the memory of a program (MEMPROF-144).
const READS_CONTENTS: AgentAccess =
    AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&READ_PROGRAM_OUTPUT), PermissionNeed::Always(&READ_PROGRAM_MEMORY)]);

/// Returns an argument of a command.
pub(crate) const fn parameter(name: &'static str, description: &'static str) -> CommandParameter {
    CommandParameter { name, description, kind: ParameterKind::Text, is_required: false }
}

/// The input of [`ATTACH`].
const PROCESS_PARAMETERS: &[CommandParameter] =
    &[parameter("process", "The number of the program's process, as the rows of memory-profiler.rows have it. Without it, it is the selected program.")];

/// The input of [`FILTER`].
const TEXT_PARAMETERS: &[CommandParameter] = &[parameter(
    "text",
    "What the rows have in their names: parts of a name, the capitals of its words as SB for StringBuilder, or pieces with * between them for any text. Objects are found by their addresses too, and in a snapshot with contents strings by their texts, if whoever runs this may read these. It is a regular expression while memory-profiler.use-regular-expressions is on. An empty one shows all. It has to be given, also when it is empty.",
)];

/// The inputs of [`SORT`].
const SORT_PARAMETERS: &[CommandParameter] = &[
    parameter("column", "The id of the column, as the state debug.memory-profiler lists them for the table. It has to be given."),
    parameter("direction", "up for the smallest first, or down. It has to be given."),
];

/// The input of [`SELECT_ROW`].
const ROW_PARAMETERS: &[CommandParameter] = &[parameter("row", "The name of the row, as the state memory-profiler.rows has it. It has to be given.")];

/// The input of [`MOVE_SPLITTER`].
const SHARE_PARAMETERS: &[CommandParameter] = &[parameter("share", "The part of the width that the trail gets, between 0.05 and 0.95. It has to be given.")];

/// Tells whether a command can run now, by what the document in front shows, and why it cannot.
type Check = fn(&MemoryAnalysis) -> Result<(), String>;

/// Registers the commands, which act on `service`, and the row in the Debug menu.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when one of them is registered already.
pub(crate) fn register_commands(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), RegistrationError> {
    let shown = service.clone();
    let show: CommandHandler = Rc::new(move |_, handler_app| shown.update(handler_app, MemoryProfilerService::show));
    CommandDispatcher::register(app, Command::new(SHOW_MEMORY_PROFILER, "Memory Profiler").with_icon(PROFILER_ICON), Some(show))?;
    register_program_commands(app, service)?;
    register_table_commands(app, service)?;
    let items = vec![MenuItem::Command(SHOW_MEMORY_PROFILER)];
    register_menu_group(app, MenuGroup { id: "memory-profiler.menu", menu: &["Debug"], place: MENU_PLACE, items })
}

/// Registers the commands for the list of programs and for the program of the session.
fn register_program_commands(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), CommandError> {
    let attached = service.clone();
    let attach: CommandHandler = Rc::new(move |arguments, handler_app| {
        if arguments.get("process").is_none() {
            // Which row is selected is nothing for an agent that may not read the rows, and neither is whether one is (MEMPROF-147).
            let refusal = |withheld| format!("The argument process has to be given, because the selected program is not told. {withheld}");
            AgentPermissions::check_reading(handler_app, &READ_PROGRAM_OUTPUT).map_err(refusal)?;
        }
        let process = arguments.get("process").map(|text| text.parse().map_err(|_| "process must be the number of a process, in digits.".to_owned()));
        let process = process.transpose()?;
        attached.update(handler_app, |this, context| this.attach(process, context))
    });
    let command = Command::new(ATTACH, "Attach Memory Profiler").with_icon("attach-to-process").with_parameters(PROCESS_PARAMETERS);
    CommandDispatcher::register(app, command.with_agent_access(ACTS_ON_PROGRAMS), Some(attach))?;
    // With an argument it needs no selected row, so that this is no run check.
    let selecting = service.clone();
    let is_selected = move |enabled_app: &App| {
        // An agent that may not read the rows gets the same answer whether one is selected or not, which is the handler's.
        AgentPermissions::check_reading(enabled_app, &READ_PROGRAM_OUTPUT).is_err()
            || selecting.read(enabled_app).current().is_some_and(|this| this.read(enabled_app).chosen_program(None).is_ok())
    };
    CommandDispatcher::set_enablement(app, ATTACH, Rc::new(is_selected));
    let refresh = acting(service, |this, _, context| {
        this.list_programs(context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(REFRESH_PROGRAMS, "Refresh Running Programs").with_icon("refresh"), Some(refresh))?;
    enable(app, REFRESH_PROGRAMS, service, |this| this.programs().map(drop).ok_or_else(|| "No list of running programs is shown.".to_owned()));
    let detach = acting(service, |this, _, context| this.detach(context));
    let detaching = Command::new(DETACH, "Detach Memory Profiler").with_icon("detach-all").with_agent_access(ACTS_ON_PROGRAMS);
    CommandDispatcher::register(app, detaching, Some(detach))?;
    enable(app, DETACH, service, MemoryAnalysis::check_can_detach);
    Ok(())
}

/// Registers the commands for the table in view.
fn register_table_commands(app: &mut App, service: &Entity<MemoryProfilerService>) -> Result<(), CommandError> {
    let filter = acting(service, |this, arguments, context| this.filter(argument(arguments, "text")?, context));
    register_reading(app, Command::new(FILTER, "Filter Memory Profiler").with_parameters(TEXT_PARAMETERS), filter)?;
    let sort = acting(service, |this, arguments, context| {
        let direction = SortDirection::from_name(argument(arguments, "direction")?).ok_or("direction must be up or down.")?;
        this.sort(argument(arguments, "column")?, direction, context)
    });
    register_reading(app, Command::new(SORT, "Sort Memory Profiler").with_parameters(SORT_PARAMETERS), sort)?;
    let select = acting(service, |this, arguments, context| this.select_row(argument(arguments, "row")?, context));
    register_reading(app, Command::new(SELECT_ROW, "Select Row in Memory Profiler").with_parameters(ROW_PARAMETERS), select)?;
    let divide = acting(service, |this, arguments, context| {
        this.set_snapshots_share(share_argument(arguments)?, context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(MOVE_SPLITTER, "Move Memory Profiler Splitter").with_parameters(SHARE_PARAMETERS), Some(divide))
}

/// Registers `command`, which an agent may run only when it may read what is in the memory of programs. Why `handler` could not do it can name something of
/// that too, so another agent does not find it in the status bar after a person ran the command (MEMPROF-143).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when the command is registered already.
pub(crate) fn register_reading(app: &mut App, command: Command, handler: CommandHandler) -> Result<(), CommandError> {
    register_guarded(app, command.with_agent_access(READS_PROGRAMS), handler)
}

/// Registers `command` as [`register_reading`] does, for something that comes from the texts and values of a program: an agent needs the permission for
/// them too (MEMPROF-144).
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when the command is registered already.
pub(crate) fn register_reading_contents(app: &mut App, command: Command, handler: CommandHandler) -> Result<(), CommandError> {
    register_guarded(app, command.with_agent_access(READS_CONTENTS), handler)
}

/// Registers `command`, whose reason for a failure only those find in the status bar who may read what is in the memory of programs.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when the command is registered already.
fn register_guarded(app: &mut App, command: Command, handler: CommandHandler) -> Result<(), CommandError> {
    let guarded: CommandHandler = Rc::new(move |arguments, handler_app| {
        let outcome = handler(arguments, handler_app);
        outcome.map_err(|reason| CommandDispatcher::reason_for(handler_app, Guarded::new(reason, Some(&READ_PROGRAM_OUTPUT))))
    });
    CommandDispatcher::register(app, command, Some(guarded))
}

/// Returns a handler that does `work` on what the document in front shows, with the arguments.
pub(crate) fn acting(
    service: &Entity<MemoryProfilerService>,
    work: impl Fn(&mut MemoryAnalysis, &CommandArguments, &mut Context<'_, MemoryAnalysis>) -> Result<(), String> + 'static,
) -> CommandHandler {
    let acted_on = service.clone();
    Rc::new(move |arguments, handler_app| {
        let analysis = acted_on.read(handler_app).current().cloned().ok_or(NOT_OPEN)?;
        analysis.update(handler_app, |this, context| work(this, arguments, context))
    })
}

/// Why a command cannot act on anything.
pub(crate) const NOT_OPEN: &str = "The Memory Profiler is not open.";

/// Lets the command `id` run without arguments only while `check` allows it for what the document in front shows. Otherwise its controls are dimmed, and
/// whoever runs it is told why.
pub(crate) fn enable(app: &mut App, id: CommandId, service: &Entity<MemoryProfilerService>, check: Check) {
    let (read, checked) = (service.clone(), service.clone());
    CommandDispatcher::set_enablement(app, id, Rc::new(move |enabled_app| check_current(&read, check, enabled_app).is_ok()));
    CommandDispatcher::set_run_check(app, id, Rc::new(move |run_app| check_current(&checked, check, run_app)));
}

/// Checks what the document in front shows with `check`.
///
/// # Errors
///
/// Returns what `check` does, or that no document is open.
pub(crate) fn check_current(service: &Entity<MemoryProfilerService>, check: Check, app: &App) -> Result<(), String> {
    let analysis = service.read(app).current().ok_or_else(|| NOT_OPEN.to_owned())?;
    check(analysis.read(app))
}

/// Returns the value of the argument `name`.
///
/// # Errors
///
/// Returns that it is missing.
pub(crate) fn argument<'arguments>(arguments: &'arguments CommandArguments, name: &str) -> Result<&'arguments str, String> {
    arguments.get(name).ok_or_else(|| format!("The argument {name} is missing."))
}

/// Runs `command` with `arguments` after the current update, for something that the user did in the document.
pub(crate) fn run_later(command: CommandId, arguments: CommandArguments, app: &mut App) {
    app.defer(move |deferred_app| {
        let outcome = CommandDispatcher::run(command, &arguments, deferred_app);
        tracing::debug!(%command, ?outcome, "the Memory Profiler");
    });
}
