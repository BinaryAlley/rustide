//! The commands of the window that act on what was collected (DIAGTOOLS-120), and the names of all its commands. All of them work without a window. None of
//! their arguments is declared as required: a command that misses one refuses with its own message, so that a tool which an agent calls without it answers as
//! the command does.

use std::rc::Rc;

use gpui::{App, Context, Entity};
use rustide_commands::{AgentAccess, Command, CommandArguments, CommandError, CommandId, CommandOutcome, CommandParameter, ParameterKind, PermissionNeed};
use rustide_user_interface::{
    CommandDispatcher, CommandHandler, FileAccess, OutputService, RUN_PROGRAMS, SettingsRegistry, open_main_at_place, register_column_commands,
};
use rustide_workspace::SourcePosition;

use crate::{
    diagnostic_tool::DiagnosticTool,
    diagnostic_tools::{CollectionStatus, DiagnosticTools},
    diagnostic_tools_window::TITLE,
    event_column::arranged_columns,
    graph_kind::GraphKind,
    session_time::SessionTime,
    time_span::TimeSpan,
};

/// Debug > Windows > Show Diagnostic Tools: shows the window (DIAGTOOLS-003).
const SHOW_DIAGNOSTIC_TOOLS: CommandId = CommandId::new("view.diagnostic-tools");
/// Toolbar and context menu: halves the time in the view (DIAGTOOLS-026).
pub(crate) const ZOOM_IN: CommandId = CommandId::new("diagnostic-tools.zoom-in");
/// Toolbar and context menu: doubles the time in the view (DIAGTOOLS-026).
pub(crate) const ZOOM_OUT: CommandId = CommandId::new("diagnostic-tools.zoom-out");
/// Toolbar and context menu: goes back to the first scale at the present (DIAGTOOLS-027).
pub(crate) const RESET_VIEW: CommandId = CommandId::new("diagnostic-tools.reset-view");
/// Context menu: fills the view with the selection (DIAGTOOLS-028).
pub(crate) const ZOOM_TO_SELECTION: CommandId = CommandId::new("diagnostic-tools.zoom-to-selection");
/// Selects a stretch of time, as dragging over a graph does (DIAGTOOLS-030).
pub(crate) const SELECT_TIME: CommandId = CommandId::new("diagnostic-tools.select-time");
/// Puts a time at the left edge of the view, as the scroll bar does (DIAGTOOLS-025).
pub(crate) const SCROLL_TO: CommandId = CommandId::new("diagnostic-tools.scroll-to");
/// Folds a graph away or back, as a click on its heading does (DIAGTOOLS-040).
pub(crate) const TOGGLE_GRAPH: CommandId = CommandId::new("diagnostic-tools.toggle-graph");
/// Select Tools: CPU Usage (DIAGTOOLS-013).
pub(crate) const TOGGLE_CPU_USAGE: CommandId = CommandId::new("diagnostic-tools.toggle-cpu-usage");
/// Select Tools: Memory Usage (DIAGTOOLS-013).
pub(crate) const TOGGLE_MEMORY_USAGE: CommandId = CommandId::new("diagnostic-tools.toggle-memory-usage");
/// Select Tools: .NET Counters, which stage 2 brings (DIAGTOOLS-095).
pub(crate) const TOGGLE_COUNTERS: CommandId = CommandId::new("diagnostic-tools.toggle-counters");
/// Select Tools: Settings..., which stage 2 brings (DIAGTOOLS-013).
pub(crate) const SETTINGS: CommandId = CommandId::new("diagnostic-tools.settings");
/// Toolbar: Output, which shows what the tools reported (DIAGTOOLS-014).
pub(crate) const SHOW_OUTPUT: CommandId = CommandId::new("diagnostic-tools.show-output");
/// The tab Counters, which stage 2 brings (DIAGTOOLS-095).
pub(crate) const SHOW_COUNTERS: CommandId = CommandId::new("diagnostic-tools.show-counters");
/// The tab Memory Usage, which stage 2 brings (DIAGTOOLS-080).
pub(crate) const SHOW_MEMORY_USAGE: CommandId = CommandId::new("diagnostic-tools.show-memory-usage");
/// The tab CPU Usage, which stage 2 brings (DIAGTOOLS-090).
pub(crate) const SHOW_CPU_USAGE: CommandId = CommandId::new("diagnostic-tools.show-cpu-usage");
/// Summary: Take Snapshot (DIAGTOOLS-081).
pub(crate) const TAKE_SNAPSHOT: CommandId = CommandId::new("diagnostic-tools.take-snapshot");
/// Summary: Record CPU Profile, which stage 2 brings (DIAGTOOLS-090).
pub(crate) const RECORD_CPU_PROFILE: CommandId = CommandId::new("diagnostic-tools.record-cpu-profile");
/// The filter's menu: shows or hides the events of a kind (DIAGTOOLS-074).
pub(crate) const TOGGLE_EVENT_KIND: CommandId = CommandId::new("diagnostic-tools.toggle-event-kind");
/// The search box of the tab Events (DIAGTOOLS-075).
pub(crate) const SEARCH_EVENTS: CommandId = CommandId::new("diagnostic-tools.search-events");
/// Selects an event (DIAGTOOLS-072).
pub(crate) const SELECT_EVENT: CommandId = CommandId::new("diagnostic-tools.select-event");
/// Selects the stretch that an event ended, as a click on its bar does (DIAGTOOLS-052).
pub(crate) const SELECT_STRETCH: CommandId = CommandId::new("diagnostic-tools.select-stretch");
/// The link below the selected event: Go to Source Code (DIAGTOOLS-072).
pub(crate) const GO_TO_SOURCE: CommandId = CommandId::new("diagnostic-tools.go-to-source");
/// The tab Summary (DIAGTOOLS-060).
pub(crate) const SHOW_SUMMARY: CommandId = CommandId::new("diagnostic-tools.show-summary");
/// The tab Events, and the link to it in Summary (DIAGTOOLS-060, DIAGTOOLS-070).
pub(crate) const SHOW_EVENTS: CommandId = CommandId::new("diagnostic-tools.show-events");
/// Closes the bar with information (DIAGTOOLS-016, DIAGTOOLS-142).
pub(crate) const CLOSE_INFORMATION: CommandId = CommandId::new("diagnostic-tools.close-information");
/// Shows the Output window, which is another feature's.
const VIEW_OUTPUT: CommandId = CommandId::new("view.output");
/// Takes a snapshot of the memory of a program, which is the Memory Profiler's.
const TAKE_MEMORY_SNAPSHOT: CommandId = CommandId::new("memory-profiler.take-snapshot");
/// The argument of [`TAKE_MEMORY_SNAPSHOT`] that says of which program, and its value for the one that is debugged.
const OF_DEBUGGED_PROGRAM: (&str, &str) = ("program", "debugged");
/// Toolbar: Select Tools (DIAGTOOLS-013).
pub(crate) const OPEN_TOOLS_MENU: CommandId = CommandId::new("diagnostic-tools.open-tools-menu");
/// Opens the context menu of the graphs (DIAGTOOLS-028).
pub(crate) const OPEN_GRAPHS_MENU: CommandId = CommandId::new("diagnostic-tools.open-graphs-menu");
/// The tab Events: Filter (DIAGTOOLS-074).
pub(crate) const OPEN_FILTER_MENU: CommandId = CommandId::new("diagnostic-tools.open-filter-menu");
/// Closes the open menu.
pub(crate) const CLOSE_MENU: CommandId = CommandId::new("diagnostic-tools.close-menu");
/// Shares the height between the graphs and the tabs (DIAGTOOLS-011).
pub(crate) const MOVE_SPLITTER: CommandId = CommandId::new("diagnostic-tools.move-splitter");

/// The commands that a later stage brings, with their names.
const LATER: [(CommandId, &str); 5] = [
    (TOGGLE_COUNTERS, ".NET Counters"),
    (SETTINGS, "Settings..."),
    (SHOW_COUNTERS, "View Performance Counters"),
    (SHOW_MEMORY_USAGE, "Show Memory Usage"),
    (SHOW_CPU_USAGE, "Show CPU Usage"),
];

/// What an agent needs to hold up or slow down the program (DIAGTOOLS-147).
const RUNS_PROGRAMS: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]);

/// Returns an argument of a command.
const fn parameter(name: &'static str, description: &'static str) -> CommandParameter {
    CommandParameter { name, description, kind: ParameterKind::Text, is_required: false }
}

/// The inputs of [`SELECT_TIME`].
const STRETCH_PARAMETERS: &[CommandParameter] = &[
    parameter("start", "One end of the stretch, in milliseconds of session time. It has to be given. What lies outside of the session is cut off."),
    parameter("end", "The other end of the stretch, in milliseconds of session time. It has to be given."),
];

/// The input of [`SCROLL_TO`].
const START_PARAMETERS: &[CommandParameter] = &[parameter(
    "start",
    "The time at the left edge of the view, in milliseconds of session time. It has to be given. From the last page on, the view follows the session again.",
)];

/// The input of [`TOGGLE_GRAPH`].
const GRAPH_PARAMETERS: &[CommandParameter] = &[parameter("graph", "The graph: events, memory or processor. It has to be given.")];

/// The input of [`TOGGLE_EVENT_KIND`].
const KIND_PARAMETERS: &[CommandParameter] = &[parameter("kind", "The kind of events: exception or output. It has to be given.")];

/// The input of [`SEARCH_EVENTS`].
const TEXT_PARAMETERS: &[CommandParameter] = &[parameter(
    "text",
    "The text that a column of the shown events has, whatever its capitals. With an empty one all are shown. It has to be given, also when it is empty.",
)];

/// The input of the commands for one event.
const EVENT_PARAMETERS: &[CommandParameter] = &[parameter("event", "The id of the event, as the state debug.diagnostic-events has it. It has to be given.")];

/// The input of [`MOVE_SPLITTER`].
const SHARE_PARAMETERS: &[CommandParameter] =
    &[parameter("share", "The share, between 0.05 and 0.95, of the height of the graphs and the tabs that the graphs get. It has to be given.")];

/// Returns the command that shows the window.
pub(crate) const fn show_command() -> Command {
    Command::new(SHOW_DIAGNOSTIC_TOOLS, "Show Diagnostic Tools").with_icon("diagnostic-tools").with_shortcut("Ctrl+Alt+F2")
}

/// Registers the commands that act on `tools`, those that a later stage brings, and those for the columns of the tab Events.
///
/// # Errors
///
/// Returns [`CommandError::DuplicateId`] when one of them is already registered.
pub(crate) fn register_commands(app: &mut App, tools: &Entity<DiagnosticTools>) -> Result<(), CommandError> {
    register_view_commands(app, tools)?;
    register_graph_commands(app, tools)?;
    register_event_commands(app, tools)?;
    for (id, tool, label) in [(TOGGLE_CPU_USAGE, DiagnosticTool::CpuUsage, "CPU Usage"), (TOGGLE_MEMORY_USAGE, DiagnosticTool::MemoryUsage, "Memory Usage")] {
        let toggle: CommandHandler = Rc::new(move |_, handler_app| {
            let is_chosen = tool.is_chosen(handler_app);
            SettingsRegistry::set(handler_app, &tool.setting(), !is_chosen);
            Ok(())
        });
        CommandDispatcher::register(app, Command::new(id, label), Some(toggle))?;
    }
    CommandDispatcher::register(app, Command::new(SHOW_OUTPUT, "Output"), Some(Rc::new(|_, handler_app| show_output(handler_app))))?;
    for (id, label) in LATER {
        CommandDispatcher::register(app, Command::new(id, label).not_implemented(), None)?;
    }
    let taking = Command::new(TAKE_SNAPSHOT, "Take Snapshot").with_agent_access(RUNS_PROGRAMS);
    let taken = tools.clone();
    let take: CommandHandler = Rc::new(move |_, handler_app| {
        check_can_take_snapshot(taken.read(handler_app))?;
        take_snapshot(handler_app)
    });
    CommandDispatcher::register(app, taking, Some(take))?;
    let recording = Command::new(RECORD_CPU_PROFILE, "Record CPU Profile").with_agent_access(RUNS_PROGRAMS);
    CommandDispatcher::register(app, recording.not_implemented(), None)?;
    register_column_commands(app, arranged_columns(), |_| {})
}

/// Shows the Output window with what the tools reported (DIAGTOOLS-014). That window is not this feature's, so it is asked with its command.
///
/// # Errors
///
/// Returns what kept the window from being shown.
fn show_output(app: &mut App) -> Result<(), String> {
    if !OutputService::choose(app, TITLE) {
        return Err("Diagnostic Tools has no output.".to_owned());
    }
    run_of_another_feature(VIEW_OUTPUT, &CommandArguments::default(), "Rustide runs without the Output window here.", app)
}

/// Checks that a snapshot of the program whose session `tools` follow can be taken now: only while it runs (DIAGTOOLS-081, MEMPROF-037). Of a session that is
/// not collected they know no more than that there is one, so the Memory Profiler has to look itself.
///
/// # Errors
///
/// Returns why not.
pub(crate) const fn check_can_take_snapshot(tools: &DiagnosticTools) -> Result<(), &'static str> {
    match tools.status() {
        CollectionStatus::Running | CollectionStatus::Skipped => Ok(()),
        CollectionStatus::NotStarted | CollectionStatus::Ended => Err("No program is being debugged, so there is nothing to take a snapshot of."),
        CollectionStatus::Paused => Err("The program is paused. A snapshot can be taken only while it runs."),
    }
}

/// Takes a snapshot of the memory of the debugged program, which opens in a document of the Memory Profiler (DIAGTOOLS-081). That is another feature, so it is
/// asked with its command.
///
/// # Errors
///
/// Returns why there is no snapshot. Nothing has changed then.
fn take_snapshot(app: &mut App) -> Result<(), String> {
    let (name, value) = OF_DEBUGGED_PROGRAM;
    // The document in front can be about another program. A command in its place that knows no such argument is run as it is.
    let command = CommandDispatcher::command(app, TAKE_MEMORY_SNAPSHOT);
    let has_choice = command.is_some_and(|known| known.parameters.iter().any(|parameter| parameter.name == name));
    let arguments = if has_choice { CommandArguments::default().with(name, value) } else { CommandArguments::default() };
    run_of_another_feature(TAKE_MEMORY_SNAPSHOT, &arguments, "Rustide runs without the Memory Profiler here.", app)
}

/// Runs `command` of another feature with `arguments`, on behalf of whoever is behind this now.
///
/// # Errors
///
/// Returns why it did not do its work, which is `missing` when there is no such feature.
fn run_of_another_feature(command: CommandId, arguments: &CommandArguments, missing: &str, app: &mut App) -> Result<(), String> {
    match CommandDispatcher::run(command, arguments, app) {
        CommandOutcome::Completed | CommandOutcome::Started { .. } | CommandOutcome::Asked { .. } => Ok(()),
        CommandOutcome::Failed { message } | CommandOutcome::NotImplemented { message } => Err(message),
        CommandOutcome::Unknown => Err(missing.to_owned()),
    }
}

/// Returns the commands of the window itself: which tab and which menu it shows, and how it is divided.
pub(crate) fn window_commands() -> [Command; 8] {
    [
        Command::new(SHOW_SUMMARY, "Show Summary"),
        Command::new(SHOW_EVENTS, "Show Events"),
        Command::new(CLOSE_INFORMATION, "Close Information of Diagnostic Tools"),
        Command::new(OPEN_TOOLS_MENU, "Select Tools"),
        Command::new(OPEN_GRAPHS_MENU, "Open Menu of Diagnostic Graphs"),
        Command::new(OPEN_FILTER_MENU, "Filter"),
        Command::new(CLOSE_MENU, "Close Menu of Diagnostic Tools"),
        Command::new(MOVE_SPLITTER, "Move Splitter of Diagnostic Tools").with_parameters(SHARE_PARAMETERS),
    ]
}

/// Returns a handler that does `work` on `tools` with the arguments.
fn acting(
    tools: &Entity<DiagnosticTools>,
    work: impl Fn(&mut DiagnosticTools, &CommandArguments, &mut Context<'_, DiagnosticTools>) -> Result<(), String> + 'static,
) -> CommandHandler {
    let acted_on = tools.clone();
    Rc::new(move |arguments, handler_app| acted_on.update(handler_app, |this, context| work(this, arguments, context)))
}

/// Tells whether a command can run now, by what was collected.
type IsEnabled = fn(&DiagnosticTools) -> bool;

/// What a command without arguments does.
type Work = fn(&mut DiagnosticTools, &mut Context<'_, DiagnosticTools>);

/// Registers the commands of the toolbar and of the graphs' context menu (DIAGTOOLS-012, DIAGTOOLS-028). They are disabled while they would change nothing.
fn register_view_commands(app: &mut App, tools: &Entity<DiagnosticTools>) -> Result<(), CommandError> {
    let commands: [(Command, Work, IsEnabled); 4] = [
        (Command::new(ZOOM_IN, "Zoom In").with_icon("zoom-in"), DiagnosticTools::zoom_in, |this| this.has_data() && this.view().can_zoom_in()),
        (Command::new(ZOOM_OUT, "Zoom Out").with_icon("zoom-out"), DiagnosticTools::zoom_out, |this| this.has_data() && this.view().can_zoom_out()),
        (Command::new(RESET_VIEW, "Reset View").with_icon("reset-view"), DiagnosticTools::reset_view, DiagnosticTools::can_reset_view),
        (Command::new(ZOOM_TO_SELECTION, "Zoom To Selection"), DiagnosticTools::zoom_to_selection, |this| this.has_data() && this.selection().is_some()),
    ];
    for (command, work, is_enabled) in commands {
        let id = command.id;
        let handler = acting(tools, move |this, _, context| {
            work(this, context);
            Ok(())
        });
        CommandDispatcher::register(app, command, Some(handler))?;
        enable(app, id, tools, is_enabled);
    }
    Ok(())
}

/// Lets the command `id` run only while `is_enabled` says so of `tools`.
fn enable(app: &mut App, id: CommandId, tools: &Entity<DiagnosticTools>, is_enabled: IsEnabled) {
    let read = tools.clone();
    CommandDispatcher::set_enablement(app, id, Rc::new(move |enabled_app| is_enabled(read.read(enabled_app))));
}

/// Registers the commands for what the mouse does on the time line (DIAGTOOLS-025, DIAGTOOLS-030, DIAGTOOLS-040).
fn register_graph_commands(app: &mut App, tools: &Entity<DiagnosticTools>) -> Result<(), CommandError> {
    let select = acting(tools, |this, arguments, context| this.select_time(TimeSpan::new(time(arguments, "start")?, time(arguments, "end")?), context));
    CommandDispatcher::register(app, Command::new(SELECT_TIME, "Select Time in Diagnostic Tools").with_parameters(STRETCH_PARAMETERS), Some(select))?;
    let scroll = acting(tools, |this, arguments, context| this.scroll_to(time(arguments, "start")?, context));
    CommandDispatcher::register(app, Command::new(SCROLL_TO, "Scroll Diagnostic Tools").with_parameters(START_PARAMETERS), Some(scroll))?;
    let toggle = acting(tools, |this, arguments, context| {
        this.toggle_graph(GraphKind::named(argument(arguments, "graph")?)?, context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(TOGGLE_GRAPH, "Collapse or Expand Diagnostic Graph").with_parameters(GRAPH_PARAMETERS), Some(toggle))
}

/// Registers the commands for the events (DIAGTOOLS-052, DIAGTOOLS-072 to DIAGTOOLS-075).
fn register_event_commands(app: &mut App, tools: &Entity<DiagnosticTools>) -> Result<(), CommandError> {
    let toggle = acting(tools, |this, arguments, context| this.toggle_event_kind(argument(arguments, "kind")?, context));
    CommandDispatcher::register(app, Command::new(TOGGLE_EVENT_KIND, "Show or Hide Kind of Events").with_parameters(KIND_PARAMETERS), Some(toggle))?;
    let search = acting(tools, |this, arguments, context| {
        this.search_events(argument(arguments, "text")?, context);
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(SEARCH_EVENTS, "Filter Events").with_parameters(TEXT_PARAMETERS), Some(search))?;
    let select = acting(tools, |this, arguments, context| this.select_event(event_number(arguments)?, context));
    CommandDispatcher::register(app, Command::new(SELECT_EVENT, "Select Diagnostic Event").with_parameters(EVENT_PARAMETERS), Some(select))?;
    let select_stretch = acting(tools, |this, arguments, context| this.select_stretch(event_number(arguments)?, context));
    CommandDispatcher::register(app, Command::new(SELECT_STRETCH, "Select Time before Event").with_parameters(EVENT_PARAMETERS), Some(select_stretch))?;
    let read = tools.clone();
    let go_to_source: CommandHandler = Rc::new(move |_, handler_app| {
        let place = read.read(handler_app).selected_place(&FileAccess::now(handler_app)).cloned();
        let place = place.ok_or_else(|| "The selected event has no place in the source code.".to_owned())?;
        let position = SourcePosition { line: place.line, column: None };
        open_main_at_place(&place.file, Some(position..position), handler_app)
    });
    CommandDispatcher::register(app, Command::new(GO_TO_SOURCE, "Go to Source Code"), Some(go_to_source))?;
    // For an agent a place outside its folders is none (DIAGTOOLS-148).
    let selected = tools.clone();
    let has_place = move |enabled_app: &App| selected.read(enabled_app).selected_place(&FileAccess::now(enabled_app)).is_some();
    CommandDispatcher::set_enablement(app, GO_TO_SOURCE, Rc::new(has_place));
    Ok(())
}

/// Returns the value of the argument `name`.
///
/// # Errors
///
/// Returns that it is missing.
fn argument<'arguments>(arguments: &'arguments CommandArguments, name: &str) -> Result<&'arguments str, String> {
    arguments.get(name).ok_or_else(|| format!("The argument {name} is missing."))
}

/// Returns the time that the argument `name` gives in milliseconds. One before the session is its beginning.
///
/// # Errors
///
/// Returns that it is missing or no number.
fn time(arguments: &CommandArguments, name: &str) -> Result<SessionTime, String> {
    let milliseconds = argument(arguments, name)?.parse::<f64>().ok().filter(|number| number.is_finite());
    milliseconds.map(SessionTime::from_milliseconds).ok_or_else(|| format!("{name} must be a number of milliseconds."))
}

/// Returns the number of the event that the argument `event` names.
///
/// # Errors
///
/// Returns that it is missing or no number.
fn event_number(arguments: &CommandArguments) -> Result<u64, String> {
    argument(arguments, "event")?.parse().map_err(|_| "event must be the id of an event, in digits.".to_owned())
}

/// Runs `command` with `arguments`, for something that the user did in the window.
pub(crate) fn run(command: CommandId, arguments: &CommandArguments, app: &mut App) {
    let outcome = CommandDispatcher::run(command, arguments, app);
    tracing::debug!(%command, ?outcome, "Diagnostic Tools");
}
