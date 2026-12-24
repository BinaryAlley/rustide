//! The Debug menu and its Windows submenu (DEBUGRUN-013, DEBUGRUN-014), with the commands of the debugger that do nothing yet.

use std::rc::Rc;

use gpui::{App, SharedString};
use rustide_commands::{AgentAccess, Command, CommandId, MenuCommandRow, MenuItem};
use rustide_user_interface::{CommandDispatcher, DebugService, GroupPlace, MenuGroup, RegistrationError, register_menu_group};

use crate::{
    build_menu::RUNS_PROGRAMS,
    build_windows::VIEW_OUTPUT,
    configuration_service::ConfigurationService,
    debug_commands::{
        BREAK_ALL, DEBUG_PROPERTIES, HOT_RELOAD, RESTART, SHOW_NEXT_STATEMENT, SHOW_THREADS_IN_SOURCE, START, START_WITHOUT_DEBUGGING, STEP_INTO, STEP_OUT,
        STEP_OVER, STOP_DEBUGGING,
    },
};

/// Where the rows go.
const DEBUG_MENU: &[&str] = &["Debug"];

/// What says that no agent may run a command of the Options window, whatever is turned on (ADR 0006, point 7).
const OPTIONS_WINDOW_ONLY: AgentAccess = AgentAccess::UserOnly { reason: "Only the user can use the Options window." };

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

/// The commands whose rows are in the menu only during a session (DEBUGRUN-013). That of Stop Debugging is there earlier (DEBUGRUN-085).
const ONLY_DURING_A_SESSION: [CommandId; 7] = [BREAK_ALL, DETACH_ALL, TERMINATE_ALL, RESTART, STEP_OUT, QUICK_WATCH, SAVE_DUMP_AS];

/// The commands whose rows are in the menu only while there is no session (DEBUGRUN-013).
const ONLY_WITHOUT_A_SESSION: [CommandId; 2] = [START_WITHOUT_DEBUGGING, REATTACH_TO_PROCESS];

/// The commands of the debugger that do nothing yet, each with its label, its shortcut and what an agent needs for it: those of the rows of the menu, in
/// the order of the rows, the two that only the toolbar shows, and those of the Windows submenu
/// (DEBUGRUN-010, DEBUGRUN-013, DEBUGRUN-014). The ones that name nothing an agent needs, and whose spec does not say yet what they will do, are decided
/// at the latest when they are implemented (ADR 0006, point 8). Quick Watch and ten windows have no shortcut here: theirs begin with Ctrl+D, which
/// duplicates a line by itself (EDITOR-106), and a key that begins a longer shortcut does nothing until the next key or a pause (open question 13 of the
/// spec).
const LATER_COMMANDS: [Command; 35] = [
    Command::new(DETACH_ALL, "Detach All").with_agent_access(RUNS_PROGRAMS),
    Command::new(TERMINATE_ALL, "Terminate All").with_agent_access(RUNS_PROGRAMS),
    Command::new(RESTART, "Restart").with_shortcut("Ctrl+Shift+F5").with_agent_access(RUNS_PROGRAMS),
    Command::new(CommandId::new("debug.performance-profiler"), "Performance Profiler...").with_shortcut("Alt+F2").with_agent_access(RUNS_PROGRAMS),
    Command::new(CommandId::new("debug.relaunch-performance-profiler"), "Relaunch Performance Profiler")
        .with_shortcut("Shift+Alt+F2")
        .with_agent_access(RUNS_PROGRAMS),
    Command::new(CommandId::new("debug.attach-to-process"), "Attach to Process...").with_shortcut("Ctrl+Alt+P").with_agent_access(RUNS_PROGRAMS),
    Command::new(REATTACH_TO_PROCESS, "Reattach to Process").with_shortcut("Shift+Alt+P").with_agent_access(RUNS_PROGRAMS),
    Command::new(CommandId::new("debug.debug-dump-file"), "Debug Dump File"),
    Command::new(QUICK_WATCH, "Quick Watch...").with_agent_access(RUNS_PROGRAMS),
    Command::new(CommandId::new("debug.toggle-breakpoint"), "Toggle Breakpoint").with_shortcut("F9"),
    Command::new(CommandId::new("debug.delete-all-breakpoints"), "Delete All Breakpoints").with_shortcut("Ctrl+Shift+F9").with_agent_access(RUNS_PROGRAMS),
    Command::new(DISABLE_ALL_BREAKPOINTS, "Disable All Breakpoints").with_agent_access(RUNS_PROGRAMS),
    Command::new(ENABLE_ALL_BREAKPOINTS, "Enable All Breakpoints").with_agent_access(RUNS_PROGRAMS),
    Command::new(CommandId::new("debug.clear-all-data-tips"), "Clear All Data Tips"),
    Command::new(CommandId::new("debug.export-data-tips"), "Export Data Tips..."),
    Command::new(CommandId::new("debug.import-data-tips"), "Import Data Tips..."),
    Command::new(SAVE_DUMP_AS, "Save Dump As..."),
    Command::new(CommandId::new("debug.options"), "Options...").with_agent_access(OPTIONS_WINDOW_ONLY),
    Command::new(DEBUG_PROPERTIES, "Debug Properties"),
    Command::new(SHOW_NEXT_STATEMENT, "Show Next Statement").with_shortcut("Alt+Num *"),
    Command::new(SHOW_THREADS_IN_SOURCE, "Show Threads in Source"),
    Command::new(CommandId::new("view.breakpoints"), "Breakpoints"),
    Command::new(CommandId::new("view.exception-settings"), "Exception Settings").with_shortcut("Ctrl+Alt+E"),
    Command::new(CommandId::new("view.diagnostic-tools"), "Show Diagnostic Tools").with_shortcut("Ctrl+Alt+F2"),
    Command::new(CommandId::new("view.tasks"), "Tasks").with_shortcut("Ctrl+Shift+D, K"),
    Command::new(CommandId::new("view.parallel-stacks"), "Parallel Stacks"),
    Command::new(CommandId::new("view.autos"), "Autos"),
    Command::new(CommandId::new("view.locals"), "Locals"),
    Command::new(CommandId::new("view.immediate"), "Immediate"),
    Command::new(CommandId::new("view.call-stack"), "Call Stack"),
    Command::new(CommandId::new("view.threads"), "Threads"),
    Command::new(CommandId::new("view.modules"), "Modules"),
    Command::new(CommandId::new("view.processes"), "Processes"),
    Command::new(CommandId::new("view.disassembly"), "Disassembly").with_shortcut("Ctrl+Alt+D"),
    Command::new(CommandId::new("view.registers"), "Registers"),
];

/// A row of the menu.
#[derive(Debug, Clone, Copy)]
enum Row {
    /// The row of a command, called as the command is.
    Command(CommandId),
    /// The row of a command that the menu calls differently than the command is called.
    Labelled(CommandId, &'static str),
    /// A row that opens a submenu whose rows are not known yet.
    Submenu(&'static str),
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
            Self::Submenu(label) => MenuItem::Submenu { label, items: Vec::new() },
            Self::Line => MenuItem::Separator,
        }
    }
}

/// The rows of the Windows submenu, which are the same with and without a session (DEBUGRUN-014).
const WINDOWS: [Row; 22] = [
    Row::later("view.breakpoints"),
    Row::later("view.exception-settings"),
    Row::Command(VIEW_OUTPUT),
    Row::later("view.diagnostic-tools"),
    Row::Line,
    Row::later("view.tasks"),
    Row::later("view.parallel-stacks"),
    Row::Submenu("Parallel Watch"),
    Row::Line,
    Row::Submenu("Watch"),
    Row::later("view.autos"),
    Row::later("view.locals"),
    Row::later("view.immediate"),
    Row::Line,
    Row::later("view.call-stack"),
    Row::later("view.threads"),
    Row::later("view.modules"),
    Row::later("view.processes"),
    Row::Line,
    Row::Submenu("Memory"),
    Row::later("view.disassembly"),
    Row::later("view.registers"),
];

/// The groups of rows between two separators below the Windows submenu, top to bottom, each with its identifier (DEBUGRUN-013). The rows of Disable All and
/// Enable All Breakpoints are there only with some breakpoints, one in the place of the other.
const GROUPS: [(&str, &[Row]); 7] = [
    (
        "debug.menu-start",
        &[
            Row::Command(START),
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
            Row::Submenu("Other Debug Targets"),
        ],
    ),
    ("debug.menu-steps", &[Row::Command(STEP_INTO), Row::Command(STEP_OVER), Row::Command(STEP_OUT)]),
    ("debug.menu-watch", &[Row::Command(QUICK_WATCH)]),
    (
        "debug.menu-breakpoints",
        &[
            Row::later("debug.toggle-breakpoint"),
            Row::Submenu("New Breakpoint"),
            Row::later("debug.delete-all-breakpoints"),
            Row::Command(DISABLE_ALL_BREAKPOINTS),
            Row::Command(ENABLE_ALL_BREAKPOINTS),
        ],
    ),
    ("debug.menu-data-tips", &[Row::later("debug.clear-all-data-tips"), Row::later("debug.export-data-tips"), Row::later("debug.import-data-tips")]),
    ("debug.menu-dump", &[Row::Command(SAVE_DUMP_AS)]),
    ("debug.menu-options", &[Row::later("debug.options"), Row::Command(DEBUG_PROPERTIES)]),
];

/// Returns what the row of the startup project's debug properties is called: after the project, or Debug Properties alone while there is no startup
/// project (DEBUGRUN-013).
fn debug_properties_label(app: &App) -> SharedString {
    let configuration = ConfigurationService::main(app);
    let startup_name = configuration.as_ref().and_then(|service| service.read(app).startup_project().map(|startup| startup.name.clone()));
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
    for id in ONLY_DURING_A_SESSION {
        CommandDispatcher::set_visibility(app, id, Rc::new(|listed_app| DebugService::phase(listed_app).is_session()));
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
