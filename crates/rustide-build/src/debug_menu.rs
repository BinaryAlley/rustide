//! The Debug menu and its Windows submenu (DEBUGRUN-013, DEBUGRUN-014), with the commands of the debugger that do nothing yet.

use std::rc::Rc;

use gpui::{App, SharedString};
use rustide_commands::{AgentAccess, Command, CommandId, CommandParameter, MenuCommandRow, MenuItem, ParameterKind};
use rustide_user_interface::{
    CommandDispatcher, DebugPhase, DebugService, GroupPlace, MenuGroup, RegistrationError, register_menu_group, register_menu_group_rows, set_submenu_icon,
    set_submenu_visibility,
};

use crate::{
    build_menu::RUNS_PROGRAMS,
    build_windows::VIEW_OUTPUT,
    configuration_service::ConfigurationService,
    debug_commands::{
        BREAK_ALL, DEBUG_PROPERTIES, HOT_RELOAD, RESTART, SHOW_THREADS_IN_SOURCE, START, START_WITHOUT_DEBUGGING, STEP_INTO, STEP_OUT, STEP_OVER,
        STOP_DEBUGGING,
    },
};

/// Where the rows go.
const DEBUG_MENU: &[&str] = &["Debug"];

/// Lets the program run on without the debugger; it does nothing yet (DEBUGRUN-013).
const DETACH_ALL: CommandId = CommandId::new("debug.detach-all");
/// Ends every debugged program; it does nothing yet (DEBUGRUN-013).
const TERMINATE_ALL: CommandId = CommandId::new("debug.terminate-all");
/// Debugs again the program that was debugged last by attaching to it; it does nothing yet (DEBUGRUN-013).
const REATTACH_TO_PROCESS: CommandId = CommandId::new("debug.reattach-to-process");
/// Opens the dialog that shows the value of an expression; it does nothing yet (DEBUGRUN-013).
const QUICK_WATCH: CommandId = CommandId::new("debug.quick-watch");
/// Writes the memory of the debugged program to a file; it does nothing yet (DEBUGRUN-013).
const SAVE_DUMP_AS: CommandId = CommandId::new("debug.save-dump-as");

/// Switches all breakpoints off. The feature with the breakpoints brings it (BREAKPOINT-005).
const DISABLE_ALL_BREAKPOINTS: CommandId = CommandId::new("debug.disable-all-breakpoints");
/// Switches all breakpoints on. The feature with the breakpoints brings it (BREAKPOINT-005).
const ENABLE_ALL_BREAKPOINTS: CommandId = CommandId::new("debug.enable-all-breakpoints");

/// The windows whose rows are in the Windows submenu only during a session, since they show something of a program that is debugged (DEBUGRUN-014).
const WINDOWS_OF_A_SESSION: [&str; 11] = [
    "view.tasks",
    "view.parallel-stacks",
    "view.autos",
    "view.locals",
    "view.call-stack",
    "view.threads",
    "view.modules",
    "view.processes",
    "view.diagnostic-analysis",
    "view.disassembly",
    "view.registers",
];

/// The submenus of the Windows submenu that are there only during a session (DEBUGRUN-014).
const SUBMENUS_OF_A_SESSION: [&str; 3] = ["Parallel Watch", "Watch", "Memory"];

/// What Set Next Statement takes (DEBUGRUN-034).
const STATEMENT_PARAMETERS: &[CommandParameter] = &[
    CommandParameter { name: "file", description: "The path of the file with the statement.", kind: ParameterKind::Path, is_required: true },
    CommandParameter { name: "line", description: "The line of the statement, counted from one.", kind: ParameterKind::Text, is_required: true },
];

/// The commands whose rows are in the menu only during a session (DEBUGRUN-013). That of Stop Debugging is there earlier (DEBUGRUN-085).
const ONLY_DURING_A_SESSION: [CommandId; 7] = [BREAK_ALL, DETACH_ALL, TERMINATE_ALL, RESTART, STEP_OUT, QUICK_WATCH, SAVE_DUMP_AS];

/// The commands whose rows are in the menu only while there is no session (DEBUGRUN-013).
const ONLY_WITHOUT_A_SESSION: [CommandId; 2] = [START_WITHOUT_DEBUGGING, REATTACH_TO_PROCESS];

/// The commands of the debugger that do nothing yet, each with its label, its shortcut and what an agent needs for it: those of the rows of the menu, in
/// the order of the rows, one that only the toolbar shows, Set Next Statement, which the debugger
/// cannot do (DEBUGRUN-034), and those of the Windows submenu (DEBUGRUN-010, DEBUGRUN-013, DEBUGRUN-014). The ones whose spec does not say yet what they
/// will do are the user's alone until they are decided, at the latest when they are implemented (ADR 0006, point 8, MCPOPTIONS-064). A feature that
/// brings the window of a row registers its command itself, which takes the place of the one here (DEBUGRUN-064).
const LATER_COMMANDS: [Command; 42] = [
    Command::new(DETACH_ALL, "Detach All").with_icon("detach-all").with_agent_access(RUNS_PROGRAMS),
    Command::new(TERMINATE_ALL, "Terminate All").with_agent_access(RUNS_PROGRAMS),
    Command::new(CommandId::new("debug.performance-profiler"), "Performance Profiler...")
        .with_icon("performance-profiler")
        .with_shortcut("Alt+F2")
        .with_agent_access(RUNS_PROGRAMS),
    Command::new(CommandId::new("debug.relaunch-performance-profiler"), "Relaunch Performance Profiler")
        .with_icon("performance-profiler")
        .with_shortcut("Shift+Alt+F2")
        .with_agent_access(RUNS_PROGRAMS),
    Command::new(CommandId::new("debug.attach-to-process"), "Attach to Process...")
        .with_icon("processes")
        .with_shortcut("Ctrl+Alt+P")
        .with_agent_access(RUNS_PROGRAMS),
    Command::new(REATTACH_TO_PROCESS, "Reattach to Process").with_icon("processes").with_shortcut("Shift+Alt+P").with_agent_access(RUNS_PROGRAMS),
    Command::new(CommandId::new("debug.debug-dump-file"), "Debug Dump File").with_icon("dump-file").with_agent_access(AgentAccess::UNDECIDED),
    Command::new(CommandId::new("debug.debug-installed-app-package"), "Debug Installed App Package...").with_agent_access(RUNS_PROGRAMS),
    Command::new(QUICK_WATCH, "Quick Watch...").with_icon("quick-watch").with_shortcut("Ctrl+D, Q").with_agent_access(RUNS_PROGRAMS),
    Command::new(CommandId::new("debug.toggle-breakpoint"), "Toggle Breakpoint").with_shortcut("F9"),
    Command::new(CommandId::new("debug.new-breakpoint-group"), "Breakpoint Group..."),
    Command::new(CommandId::new("debug.new-function-breakpoint"), "Function Breakpoint...")
        .with_shortcut("Ctrl+K, B")
        .with_agent_access(AgentAccess::UNDECIDED),
    Command::new(CommandId::new("debug.new-data-breakpoint"), "Data Breakpoint...").with_agent_access(AgentAccess::UNDECIDED),
    Command::new(CommandId::new("debug.delete-all-breakpoints"), "Delete All Breakpoints")
        .with_icon("delete-all-breakpoints")
        .with_shortcut("Ctrl+Shift+F9")
        .with_agent_access(RUNS_PROGRAMS),
    Command::new(DISABLE_ALL_BREAKPOINTS, "Disable All Breakpoints").with_icon("disable-all-breakpoints").with_agent_access(RUNS_PROGRAMS),
    Command::new(ENABLE_ALL_BREAKPOINTS, "Enable All Breakpoints").with_agent_access(RUNS_PROGRAMS),
    Command::new(CommandId::new("debug.clear-all-data-tips"), "Clear All Data Tips").with_agent_access(AgentAccess::UNDECIDED),
    Command::new(CommandId::new("debug.export-data-tips"), "Export Data Tips...").with_agent_access(AgentAccess::UNDECIDED),
    Command::new(CommandId::new("debug.import-data-tips"), "Import Data Tips...").with_agent_access(AgentAccess::UNDECIDED),
    Command::new(SAVE_DUMP_AS, "Save Dump As...").with_agent_access(AgentAccess::UNDECIDED),
    Command::new(DEBUG_PROPERTIES, "Debug Properties").with_agent_access(AgentAccess::UNDECIDED),
    Command::new(CommandId::new("debug.set-next-statement"), "Set Next Statement").with_parameters(STATEMENT_PARAMETERS).with_agent_access(RUNS_PROGRAMS),
    Command::new(SHOW_THREADS_IN_SOURCE, "Show Threads in Source"),
    Command::new(CommandId::new("view.breakpoints"), "Breakpoints").with_icon("breakpoints-window").with_shortcut("Ctrl+D, B"),
    Command::new(CommandId::new("view.exception-settings"), "Exception Settings").with_icon("exception-settings").with_shortcut("Ctrl+Alt+E"),
    Command::new(CommandId::new("view.diagnostic-tools"), "Show Diagnostic Tools").with_icon("diagnostic-tools").with_shortcut("Ctrl+Alt+F2"),
    Command::new(CommandId::new("view.tasks"), "Tasks").with_icon("debug-tasks").with_shortcut("Ctrl+Shift+D, K"),
    Command::new(CommandId::new("view.parallel-stacks"), "Parallel Stacks").with_icon("parallel-stacks").with_shortcut("Ctrl+D, S"),
    Command::new(CommandId::new("view.autos"), "Autos").with_icon("autos").with_shortcut("Ctrl+D, A"),
    Command::new(CommandId::new("view.locals"), "Locals").with_icon("locals").with_shortcut("Ctrl+D, L"),
    Command::new(CommandId::new("view.watch-1"), "Watch 1").with_icon("quick-watch").with_shortcut("Ctrl+D, W"),
    Command::new(CommandId::new("view.watch-2"), "Watch 2").with_icon("quick-watch").with_shortcut("Ctrl+Alt+W, 2"),
    Command::new(CommandId::new("view.watch-3"), "Watch 3").with_icon("quick-watch").with_shortcut("Ctrl+Alt+W, 3"),
    Command::new(CommandId::new("view.watch-4"), "Watch 4").with_icon("quick-watch").with_shortcut("Ctrl+Alt+W, 4"),
    Command::new(CommandId::new("view.immediate"), "Immediate").with_icon("immediate-window").with_shortcut("Ctrl+D, I"),
    Command::new(CommandId::new("view.call-stack"), "Call Stack").with_icon("call-stack").with_shortcut("Ctrl+D, C"),
    Command::new(CommandId::new("view.threads"), "Threads").with_icon("threads-window").with_shortcut("Ctrl+D, T"),
    Command::new(CommandId::new("view.modules"), "Modules").with_icon("modules-window").with_shortcut("Ctrl+D, M"),
    Command::new(CommandId::new("view.processes"), "Processes").with_icon("processes").with_shortcut("Ctrl+D, P"),
    Command::new(CommandId::new("view.diagnostic-analysis"), "Diagnostic Analysis").with_icon("diagnostic-analysis").with_shortcut("Ctrl+Shift+Alt+D"),
    Command::new(CommandId::new("view.disassembly"), "Disassembly").with_icon("disassembly").with_shortcut("Ctrl+Alt+D"),
    Command::new(CommandId::new("view.registers"), "Registers").with_icon("registers").with_shortcut("Ctrl+D, R"),
];

/// A row of the menu.
#[derive(Debug, Clone, Copy)]
enum Row {
    /// The row of a command, called as the command is.
    Command(CommandId),
    /// The row of a command that the menu calls differently than the command is called.
    Labelled(CommandId, &'static str),
    /// A row that opens a submenu with these rows, or with none while they are not known yet.
    Submenu(&'static str, &'static [Self]),
    /// A separator line inside a submenu.
    Line,
}

impl Row {
    /// Returns the row of the command `id`, which does nothing yet and is called as [`LATER_COMMANDS`] says.
    const fn later(id: &'static str) -> Self {
        Self::Command(CommandId::new(id))
    }

    /// Returns the row as a menu takes it.
    fn to_item(self) -> MenuItem {
        match self {
            Self::Command(id) => MenuItem::Command(id),
            Self::Labelled(id, label) => MenuItem::CommandRow(MenuCommandRow::new(id).with_label(label)),
            Self::Submenu(label, rows) => MenuItem::Submenu { label, items: rows.iter().copied().map(Self::to_item).collect() },
            Self::Line => MenuItem::Separator,
        }
    }
}

/// The rows of the Windows submenu, those of [`WINDOWS_OF_A_SESSION`] and [`SUBMENUS_OF_A_SESSION`] only during a session (DEBUGRUN-014).
const WINDOWS: [Row; 23] = [
    Row::later("view.breakpoints"),
    Row::later("view.exception-settings"),
    Row::Command(VIEW_OUTPUT),
    Row::later("view.diagnostic-tools"),
    Row::Line,
    Row::later("view.tasks"),
    Row::later("view.parallel-stacks"),
    Row::Submenu("Parallel Watch", &[]),
    Row::Line,
    Row::Submenu("Watch", &[Row::later("view.watch-1"), Row::later("view.watch-2"), Row::later("view.watch-3"), Row::later("view.watch-4")]),
    Row::later("view.autos"),
    Row::later("view.locals"),
    Row::later("view.immediate"),
    Row::Line,
    Row::later("view.call-stack"),
    Row::later("view.threads"),
    Row::later("view.modules"),
    Row::later("view.processes"),
    Row::later("view.diagnostic-analysis"),
    Row::Line,
    Row::Submenu("Memory", &[]),
    Row::later("view.disassembly"),
    Row::later("view.registers"),
];

/// The rows of the New Breakpoint submenu (DEBUGRUN-013).
const NEW_BREAKPOINT: &[Row] = &[
    Row::Labelled(CommandId::new("debug.new-breakpoint-group"), "Breakpoint Group..."),
    Row::later("debug.new-function-breakpoint"),
    Row::later("debug.new-data-breakpoint"),
];

/// The identifier of the group of [`START_ROWS`].
const START_GROUP: &str = "debug.menu-start";

/// The label of the submenu for a new launch profile, which has the gear for its icon (DEBUGRUN-013).
const NEW_PROFILE: &str = "New Profile";

/// The rows about starting, ending and attaching. That of Start is called so except while the program is paused (DEBUGRUN-013).
const START_ROWS: &[Row] = &[
    Row::Submenu(NEW_PROFILE, &[]),
    Row::Labelled(START, "Start Debugging"),
    Row::Command(START_WITHOUT_DEBUGGING),
    Row::Command(BREAK_ALL),
    Row::Command(STOP_DEBUGGING),
    Row::Command(DETACH_ALL),
    Row::Command(TERMINATE_ALL),
    Row::Command(RESTART),
    Row::Labelled(HOT_RELOAD, "Apply Code Changes"),
    Row::later("debug.performance-profiler"),
    Row::later("debug.relaunch-performance-profiler"),
    Row::later("debug.attach-to-process"),
    Row::Command(REATTACH_TO_PROCESS),
    Row::later("debug.debug-dump-file"),
    Row::Submenu("Other Debug Targets", &[Row::later("debug.debug-installed-app-package")]),
];

/// The groups of rows between two separators below the Windows submenu, top to bottom, each with its identifier (DEBUGRUN-013). The rows of Disable All and
/// Enable All Breakpoints are there only with some breakpoints, one in the place of the other.
const GROUPS: [(&str, &[Row]); 7] = [
    (START_GROUP, START_ROWS),
    ("debug.menu-steps", &[Row::Command(STEP_INTO), Row::Command(STEP_OVER), Row::Command(STEP_OUT)]),
    ("debug.menu-watch", &[Row::Command(QUICK_WATCH)]),
    (
        "debug.menu-breakpoints",
        &[
            Row::later("debug.toggle-breakpoint"),
            Row::Submenu("New Breakpoint", NEW_BREAKPOINT),
            Row::later("debug.delete-all-breakpoints"),
            Row::Command(DISABLE_ALL_BREAKPOINTS),
            Row::Command(ENABLE_ALL_BREAKPOINTS),
        ],
    ),
    ("debug.menu-data-tips", &[Row::later("debug.clear-all-data-tips"), Row::later("debug.export-data-tips"), Row::later("debug.import-data-tips")]),
    ("debug.menu-dump", &[Row::Command(SAVE_DUMP_AS)]),
    ("debug.menu-options", &[Row::Command(CommandId::new("debug.options")), Row::Command(DEBUG_PROPERTIES)]),
];

/// Returns [`START_ROWS`] as they are now: while the program is paused, the row of Start is called as its command is then, Continue (DEBUGRUN-013).
fn start_rows(app: &App) -> Vec<MenuItem> {
    let is_paused = matches!(DebugService::phase(app), DebugPhase::Paused);
    let shown = |row: Row| if is_paused && matches!(row, Row::Labelled(START, _)) { Row::Command(START) } else { row };
    START_ROWS.iter().copied().map(|row| shown(row).to_item()).collect()
}

/// Returns what the row of the startup project's debug properties is called: after the project, or Debug Properties alone while there is no startup
/// project (DEBUGRUN-013).
fn debug_properties_label(app: &App) -> SharedString {
    let configuration = ConfigurationService::main(app);
    let startup_name = configuration.as_ref().map(|service| service.read(app)).and_then(|service| {
        // A launch profile is of several projects.
        let startup = service.startup_project().filter(|_| service.chosen_profile(app).is_none());
        startup.map(|project| project.name.clone())
    });
    startup_name.map_or_else(|| "Debug Properties".into(), |name| format!("{name} Debug Properties").into())
}

/// Adds the Windows submenu and the rows below it to the Debug menu, and lists the commands of the debugger that do nothing yet as not implemented. The
/// rows that the table of DEBUGRUN-013 names for a session only, or for no session only, are in the menu then.
///
/// # Errors
///
/// Returns a [`RegistrationError`] when a placeholder or a group with the same identifier is registered already.
pub(crate) fn register_debug_menu(app: &mut App) -> Result<(), RegistrationError> {
    for command in LATER_COMMANDS {
        CommandDispatcher::register_placeholder(app, command)?;
    }
    let windows = MenuItem::Submenu { label: "Windows", items: WINDOWS.into_iter().map(Row::to_item).collect() };
    register_menu_group(app, MenuGroup { id: "debug.menu-windows", menu: DEBUG_MENU, place: GroupPlace::new(100), items: vec![windows] })?;
    for (place, (id, rows)) in (2_u32..).zip(GROUPS) {
        let items = rows.iter().copied().map(Row::to_item).collect();
        register_menu_group(app, MenuGroup { id, menu: DEBUG_MENU, place: GroupPlace::new(place.saturating_mul(100)), items })?;
    }
    register_menu_group_rows(app, START_GROUP, Rc::new(start_rows))?;
    set_submenu_icon(app, NEW_PROFILE, "gear");
    for id in ONLY_DURING_A_SESSION.into_iter().chain(WINDOWS_OF_A_SESSION.map(CommandId::new)) {
        CommandDispatcher::set_visibility(app, id, Rc::new(|listed_app| DebugService::phase(listed_app).is_session()));
    }
    for label in SUBMENUS_OF_A_SESSION {
        set_submenu_visibility(app, label, Rc::new(|listed_app| DebugService::phase(listed_app).is_session()));
    }
    CommandDispatcher::set_visibility(app, STOP_DEBUGGING, Rc::new(DebugService::can_stop));
    for id in ONLY_WITHOUT_A_SESSION {
        CommandDispatcher::set_visibility(app, id, Rc::new(|listed_app| !DebugService::phase(listed_app).is_session()));
    }
    for id in [DISABLE_ALL_BREAKPOINTS, ENABLE_ALL_BREAKPOINTS] {
        // Without the feature there are no breakpoints. It says when the rows are there, whichever of the two is registered first.
        if !CommandDispatcher::is_implemented(app, id) {
            CommandDispatcher::set_visibility(app, id, Rc::new(|_| false));
        }
    }
    CommandDispatcher::set_label(app, DEBUG_PROPERTIES, Rc::new(debug_properties_label));
    Ok(())
}
