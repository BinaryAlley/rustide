//! Behavior tests for the Debug menu and its Windows submenu (specs/debugger/running-and-stepping.md, DEBUGRUN-013 and DEBUGRUN-014), read as automation
//! reads them.

use std::path::Path;

use rustide_commands::{CommandArguments, CommandId, CommandOutcome, shortcut_keystrokes};
use rustide_user_interface::{CommandDispatcher, submenu_icon};
use serde_json::{Value, json};

use crate::{
    build_shell::BuildShell,
    debugging_shell::{BREAK_ALL, DebuggingShell, START, STEP_INTO, STEP_OUT, STEP_OVER, STOP_DEBUGGING},
};

/// The command that starts the startup project without the debugger.
const START_WITHOUT_DEBUGGING: &str = "debug.start-without-debugging";

/// The command that shows the Output window, which the feature of that window brings.
const OUTPUT: &str = "view.output";

/// The command of the row that is called after the startup project.
const DEBUG_PROPERTIES: &str = "debug.debug-properties";

/// What a row is expected to show.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Row {
    /// A row that runs the command with this identifier, which works, under this label.
    Runs(&'static str, &'static str),
    /// A red row of the command with this identifier, which does nothing yet, under this label.
    Red(&'static str, &'static str),
    /// A row that runs the command with this identifier, which another feature brings, under this label. It is red while that feature is not there.
    Shows(&'static str, &'static str),
    /// A red row with this label that opens a submenu, which has no rows yet.
    Opens(&'static str),
    /// A red row with this label that opens a submenu with these rows, none of which does anything yet.
    Holds(&'static str, &'static [Self]),
    /// A separator line.
    Line,
}

/// The rows of the submenu Other Debug Targets (DEBUGRUN-013).
const OTHER_DEBUG_TARGETS: &[Row] = &[Row::Red("debug.debug-installed-app-package", "Debug Installed App Package...")];

/// The rows of the submenu New Breakpoint (DEBUGRUN-013).
const NEW_BREAKPOINT: &[Row] = &[
    Row::Red("debug.new-breakpoint-group", "Breakpoint Group..."),
    Row::Red("debug.new-function-breakpoint", "Function Breakpoint..."),
    Row::Red("debug.new-data-breakpoint", "Data Breakpoint..."),
];

/// The rows below the Windows submenu while there is no session and the startup project is Zeta (DEBUGRUN-013).
const ROWS_WITHOUT_A_SESSION: &[Row] = &[
    Row::Line,
    Row::Opens("New Profile"),
    Row::Runs(START, "Start Debugging"),
    Row::Runs(START_WITHOUT_DEBUGGING, "Start Without Debugging"),
    Row::Red("debug.hot-reload", "Apply Code Changes"),
    Row::Red("debug.performance-profiler", "Performance Profiler..."),
    Row::Red("debug.relaunch-performance-profiler", "Relaunch Performance Profiler"),
    Row::Red("debug.attach-to-process", "Attach to Process..."),
    Row::Red("debug.reattach-to-process", "Reattach to Process"),
    Row::Red("debug.debug-dump-file", "Debug Dump File"),
    Row::Holds("Other Debug Targets", OTHER_DEBUG_TARGETS),
    Row::Line,
    Row::Runs(STEP_INTO, "Step Into"),
    Row::Runs(STEP_OVER, "Step Over"),
    Row::Line,
    Row::Red("debug.toggle-breakpoint", "Toggle Breakpoint"),
    Row::Holds("New Breakpoint", NEW_BREAKPOINT),
    Row::Red("debug.delete-all-breakpoints", "Delete All Breakpoints"),
    Row::Line,
    Row::Red("debug.clear-all-data-tips", "Clear All Data Tips"),
    Row::Red("debug.export-data-tips", "Export Data Tips..."),
    Row::Red("debug.import-data-tips", "Import Data Tips..."),
    Row::Line,
    Row::Runs("debug.options", "Options..."),
    Row::Red(DEBUG_PROPERTIES, "Zeta Debug Properties"),
];

/// The rows below the Windows submenu while the program of Zeta is paused (DEBUGRUN-013).
const ROWS_WHILE_PAUSED: &[Row] = &[
    Row::Line,
    Row::Opens("New Profile"),
    Row::Runs(START, "Continue"),
    Row::Runs(BREAK_ALL, "Break All"),
    Row::Runs(STOP_DEBUGGING, "Stop Debugging"),
    Row::Red("debug.detach-all", "Detach All"),
    Row::Red("debug.terminate-all", "Terminate All"),
    Row::Runs("debug.restart", "Restart"),
    Row::Red("debug.hot-reload", "Apply Code Changes"),
    Row::Red("debug.performance-profiler", "Performance Profiler..."),
    Row::Red("debug.relaunch-performance-profiler", "Relaunch Performance Profiler"),
    Row::Red("debug.attach-to-process", "Attach to Process..."),
    Row::Red("debug.debug-dump-file", "Debug Dump File"),
    Row::Holds("Other Debug Targets", OTHER_DEBUG_TARGETS),
    Row::Line,
    Row::Runs(STEP_INTO, "Step Into"),
    Row::Runs(STEP_OVER, "Step Over"),
    Row::Runs(STEP_OUT, "Step Out"),
    Row::Line,
    Row::Red("debug.quick-watch", "Quick Watch..."),
    Row::Line,
    Row::Red("debug.toggle-breakpoint", "Toggle Breakpoint"),
    Row::Holds("New Breakpoint", NEW_BREAKPOINT),
    Row::Red("debug.delete-all-breakpoints", "Delete All Breakpoints"),
    Row::Line,
    Row::Red("debug.clear-all-data-tips", "Clear All Data Tips"),
    Row::Red("debug.export-data-tips", "Export Data Tips..."),
    Row::Red("debug.import-data-tips", "Import Data Tips..."),
    Row::Line,
    Row::Red("debug.save-dump-as", "Save Dump As..."),
    Row::Line,
    Row::Runs("debug.options", "Options..."),
    Row::Red(DEBUG_PROPERTIES, "Zeta Debug Properties"),
];

/// The rows of the Windows submenu without a session (DEBUGRUN-014).
const WINDOWS_WITHOUT_A_SESSION: &[Row] = &[
    Row::Red("view.breakpoints", "Breakpoints"),
    Row::Red("view.exception-settings", "Exception Settings"),
    Row::Shows(OUTPUT, "Output"),
    Row::Red("view.diagnostic-tools", "Show Diagnostic Tools"),
    Row::Line,
    Row::Red("view.immediate", "Immediate"),
];

/// The rows of the submenu Watch (VARIABLES-110).
const WATCHES: &[Row] =
    &[Row::Red("view.watch-1", "Watch 1"), Row::Red("view.watch-2", "Watch 2"), Row::Red("view.watch-3", "Watch 3"), Row::Red("view.watch-4", "Watch 4")];

/// The rows of the Windows submenu during a session (DEBUGRUN-014).
const WINDOWS: &[Row] = &[
    Row::Red("view.breakpoints", "Breakpoints"),
    Row::Red("view.exception-settings", "Exception Settings"),
    Row::Shows(OUTPUT, "Output"),
    Row::Red("view.diagnostic-tools", "Show Diagnostic Tools"),
    Row::Line,
    Row::Red("view.tasks", "Tasks"),
    Row::Red("view.parallel-stacks", "Parallel Stacks"),
    Row::Opens("Parallel Watch"),
    Row::Line,
    Row::Holds("Watch", WATCHES),
    Row::Red("view.autos", "Autos"),
    Row::Red("view.locals", "Locals"),
    Row::Red("view.immediate", "Immediate"),
    Row::Line,
    Row::Red("view.call-stack", "Call Stack"),
    Row::Red("view.threads", "Threads"),
    Row::Red("view.modules", "Modules"),
    Row::Red("view.processes", "Processes"),
    Row::Red("view.diagnostic-analysis", "Diagnostic Analysis"),
    Row::Line,
    Row::Opens("Memory"),
    Row::Red("view.disassembly", "Disassembly"),
    Row::Red("view.registers", "Registers"),
];

/// The red rows that have no icon (DEBUGRUN-013).
const WITHOUT_AN_ICON: &[&str] = &[
    "debug.terminate-all",
    "debug.toggle-breakpoint",
    "debug.clear-all-data-tips",
    "debug.export-data-tips",
    "debug.import-data-tips",
    "debug.save-dump-as",
    DEBUG_PROPERTIES,
];

/// Returns the Debug menu, as the state `shell.menus` lists it.
fn debug_menu(shell: &BuildShell) -> Value {
    let menus = shell.state("shell.menus");
    menus.as_array().and_then(|all| all.iter().find(|menu| menu.get("label") == Some(&json!("Debug")))).cloned().unwrap_or_default()
}

/// Returns the rows of the Debug menu.
fn rows(shell: &BuildShell) -> Vec<Value> {
    debug_menu(shell).get("rows").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the rows of the Debug menu below its first one, the Windows submenu.
fn rows_below_windows(shell: &BuildShell) -> Vec<Value> {
    rows(shell).into_iter().skip(1).collect()
}

/// Returns the Windows submenu, the first row of the Debug menu.
fn windows(shell: &BuildShell) -> Value {
    rows(shell).into_iter().next().unwrap_or_default()
}

/// Returns whether the command `id` does something in `shell`.
fn is_implemented(shell: &BuildShell, id: &'static str) -> bool {
    shell.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(id)))
}

/// Returns whether `row` is what `expected` says. The shortcut of a row is that of its command, and none while the command is not registered.
fn is_as_expected(shell: &BuildShell, row: &Value, expected: Row) -> bool {
    let (command, label, is_implemented) = match expected {
        Row::Line => return *row == json!({ "kind": "separator" }),
        Row::Opens(label) => return *row == json!({ "kind": "submenu", "label": label, "isImplemented": false, "rows": [] }),
        Row::Holds(label, held) => {
            let rows = row.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
            let told = ["kind", "label", "isImplemented"].map(|name| row.get(name).cloned().unwrap_or_default());
            return told == [json!("submenu"), json!(label), json!(false)] && differences(shell, &rows, held).is_empty();
        }
        Row::Runs(command, label) => (command, label, true),
        Row::Shows(command, label) => (command, label, is_implemented(shell, command)),
        Row::Red(command, label) => (command, label, false),
    };
    let shortcut = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(command))).and_then(|registered| registered.shortcut);
    let shown = ["kind", "command", "label", "shortcut", "isImplemented"].map(|name| row.get(name).cloned().unwrap_or_default());
    shown == [json!("command"), json!(command), json!(label), json!(shortcut), json!(is_implemented)]
}

/// Returns how `rows` differ from `expected`, one line for each difference.
fn differences(shell: &BuildShell, rows: &[Value], expected: &[Row]) -> Vec<String> {
    let wrong = rows.iter().zip(expected).enumerate().filter(|(_, (row, expected_row))| !is_as_expected(shell, row, **expected_row));
    let count = (rows.len() != expected.len()).then(|| format!("there are {} rows, not {}", rows.len(), expected.len()));
    wrong.map(|(index, (row, expected_row))| format!("row {index}: {row} is not {expected_row:?}")).chain(count).collect()
}

/// Covers DEBUGRUN-013, NOTDONE-001 and NOTDONE-002: without a session the menu lists the rows of the table that are there then, in order and in their
/// groups, those that do nothing yet in red. The title is not red, because rows work.
#[test]
fn debug_menu_when_there_is_no_session_should_list_its_rows_in_order() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");

    // Act
    let differences = differences(&debugging.shell, &rows_below_windows(&debugging.shell), ROWS_WITHOUT_A_SESSION);

    // Assert
    assert!(differences.is_empty(), "{}", differences.join("\n"));
    assert_eq!(debug_menu(&debugging.shell).get("isImplemented"), Some(&json!(true)));
}

/// Covers DEBUGRUN-013 and DEBUGRUN-075: during a session the menu lists the rows that the table names for it and leaves out those that it names for no
/// session; Start Debugging reads Continue while the program is paused. When the session has ended the rows are those without a session again.
#[test]
fn debug_menu_when_the_program_is_paused_should_list_the_rows_of_a_session() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let _program = debugging.start_paused().expect("the program pauses");

    // Act
    let while_paused = differences(&debugging.shell, &rows_below_windows(&debugging.shell), ROWS_WHILE_PAUSED);
    debugging.shell.run(STOP_DEBUGGING);
    let has_ended = debugging.wait_for_session("stopped");
    let afterwards = differences(&debugging.shell, &rows_below_windows(&debugging.shell), ROWS_WITHOUT_A_SESSION);

    // Assert
    assert!(has_ended, "the session goes on: {}", debugging.session());
    assert!(while_paused.is_empty(), "while paused:\n{}", while_paused.join("\n"));
    assert!(afterwards.is_empty(), "after the session:\n{}", afterwards.join("\n"));
}

/// Covers DEBUGRUN-013 and DEBUGRUN-075: the rows of the commands of a session are enabled when their commands are, so a row that cannot run is dimmed.
#[test]
fn debug_menu_when_the_session_changes_should_enable_the_rows_whose_commands_can_run() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let shell = &debugging.shell;
    let enabled = |commands: &[&'static str]| -> Vec<(&'static str, Option<bool>, bool)> {
        let shown = rows(shell);
        let row_of = |command: &str| shown.iter().find(|row| row.get("command") == Some(&json!(command)));
        commands
            .iter()
            .map(|command| (*command, row_of(command).and_then(|row| row.get("isEnabled")).and_then(Value::as_bool), shell.is_enabled(command)))
            .collect()
    };

    // Act
    let at_rest = enabled(&[START, START_WITHOUT_DEBUGGING, STEP_INTO, STEP_OVER]);
    let _program = debugging.start_running().expect("the program runs");
    let while_running = enabled(&[START, BREAK_ALL, STOP_DEBUGGING, STEP_INTO, STEP_OVER, STEP_OUT]);

    // Assert
    assert_eq!(at_rest, [(START, Some(true), true), (START_WITHOUT_DEBUGGING, Some(true), true), (STEP_INTO, Some(true), true), (STEP_OVER, Some(true), true)]);
    assert_eq!(
        while_running,
        [
            (START, Some(false), false),
            (BREAK_ALL, Some(true), true),
            (STOP_DEBUGGING, Some(true), true),
            (STEP_INTO, Some(false), false),
            (STEP_OVER, Some(false), false),
            (STEP_OUT, Some(false), false),
        ]
    );
}

/// Covers DEBUGRUN-013: the row of Start has its longer name also while the program starts and runs, and only the row has it: the command is called Start.
#[test]
fn start_row_when_the_program_is_not_paused_should_read_start_debugging_while_the_command_is_called_start() {
    for state in ["stopped", "starting", "running"] {
        // Arrange
        let (debugging, _program) = DebuggingShell::in_state(state).expect("the session gets into the state");

        // Act
        let row = rows(&debugging.shell).into_iter().find(|row| row.get("command") == Some(&json!(START))).unwrap_or_default();

        // Assert
        assert_eq!(row.get("label"), Some(&json!("Start Debugging")), "{state}");
        let label = debugging.shell.context.read(|app| CommandDispatcher::label(app, CommandId::new(START)));
        assert_eq!(label.as_ref(), "Start", "{state}");
    }
}

/// Covers DEBUGRUN-013, DEBUGRUN-014, MENUBAR-056 and AGENTS.md rule 16: of the rows that open a submenu only New Profile has an icon, the gear, which was
/// drawn.
#[test]
fn submenu_icon_when_the_menu_is_registered_should_be_the_gear_of_new_profile_only() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let rows = ROWS_WITHOUT_A_SESSION.iter().chain(ROWS_WHILE_PAUSED).chain(WINDOWS);
    let submenus = rows.filter_map(|row| if let Row::Opens(label) | Row::Holds(label, _) = row { Some(*label) } else { None }).chain(["Windows"]);

    for label in submenus {
        // Act
        let icon = debugging.shell.context.read(|app| submenu_icon(label, app));

        // Assert
        assert_eq!(icon, (label == "New Profile").then_some("gear"), "{label}");
    }
    assert!(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/source/gear.pcraft").is_file(), "the gear was not drawn");
}

/// Covers DEBUGRUN-014 and NOTDONE-002: the Windows submenu is the first row of the menu and holds the debugger's windows in their groups, those that show
/// something of a running program only during a session. Its row is red until one of its rows works, which Output does where the Output window is there.
#[test]
fn windows_submenu_when_read_should_list_the_windows_of_the_debugger_in_their_groups() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let read = |expected: &[Row]| {
        let submenu = windows(&debugging.shell);
        let inside = submenu.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
        let told = ["kind", "label", "isImplemented"].map(|name| submenu.get(name).cloned().unwrap_or_default());
        (told, differences(&debugging.shell, &inside, expected))
    };

    // Act
    let without_a_session = read(WINDOWS_WITHOUT_A_SESSION);
    let _program = debugging.start_running().expect("the program runs");
    let during_a_session = read(WINDOWS);
    debugging.shell.run(STOP_DEBUGGING);
    let has_ended = debugging.wait_for_session("stopped");
    let afterwards = read(WINDOWS_WITHOUT_A_SESSION);

    // Assert
    let expected = ([json!("submenu"), json!("Windows"), json!(is_implemented(&debugging.shell, OUTPUT))], Vec::new());
    assert_eq!(without_a_session, expected, "without a session");
    assert_eq!(during_a_session, expected, "during a session");
    assert!(has_ended, "the session goes on: {}", debugging.session());
    assert_eq!(afterwards, expected, "after the session");
}

/// Covers DEBUGRUN-013: the last row is called after the startup project, and Debug Properties alone while there is none.
#[test]
fn debug_properties_row_when_the_startup_project_changes_should_be_called_after_it() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let without_projects = BuildShell::new().expect("the shell can be set up");
    let label = |shell: &BuildShell| rows(shell).last().and_then(|row| row.get("label")).cloned().unwrap_or_default();

    // Act
    let of_first = label(&debugging.shell);
    let alpha = CommandArguments::default().with("project", debugging.shell.path_of("Alpha/Alpha.csproj").to_string_lossy());
    debugging.shell.run_with("debug.select-startup-item", &alpha);
    let of_chosen = label(&debugging.shell);
    let without_startup_item = label(&without_projects);

    // Assert
    assert_eq!((of_first, of_chosen), (json!("Zeta Debug Properties"), json!("Alpha Debug Properties")));
    assert_eq!(without_startup_item, json!("Debug Properties"));
}

/// Covers DEBUGRUN-013, DEBUGRUN-014 and AGENTS.md rules 30 and 61: the command of every red row of the menu and of its Windows submenu is registered, so
/// that an agent finds it too, says that it does nothing yet, and has only keys that can be pressed.
#[test]
fn run_when_the_command_of_a_red_row_runs_should_say_that_it_is_not_implemented() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let rows = ROWS_WITHOUT_A_SESSION.iter().chain(ROWS_WHILE_PAUSED).chain(WINDOWS).chain(OTHER_DEBUG_TARGETS).chain(NEW_BREAKPOINT);
    let red = rows.filter_map(|row| if let Row::Red(id, _) = row { Some(*id) } else { None });

    for id in red {
        // Act
        let outcome = debugging.shell.run(id);

        // Assert
        let command = debugging.shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id)));
        let shortcuts = command.map(|registered| registered.shortcut.into_iter().chain(registered.more_shortcuts.iter().copied()).collect::<Vec<_>>());
        assert!(matches!(outcome, CommandOutcome::NotImplemented { .. }), "{id}: {outcome:?}");
        assert!(shortcuts.as_ref().is_some_and(|texts| texts.iter().all(|text| shortcut_keystrokes(text).is_some())), "{id}: {shortcuts:?}");
    }
}

/// Covers DEBUGRUN-013, DEBUGRUN-014 and AGENTS.md rule 16: the rows for which the spec names an icon have one, which was drawn, and those for which it
/// says that they have none have none.
#[test]
fn commands_of_the_menu_when_registered_should_have_the_icons_that_were_drawn_for_them() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/source");
    let rows = || ROWS_WITHOUT_A_SESSION.iter().chain(ROWS_WHILE_PAUSED).chain(WINDOWS);
    let red = rows().filter_map(|row| if let Row::Red(id, _) = row { Some(*id) } else { None });

    for id in red {
        // Act
        let command = debugging.shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id)));

        // Assert
        let icon = command.and_then(|registered| registered.icon);
        assert_eq!(icon.is_some(), !WITHOUT_AN_ICON.contains(&id), "{id}: {icon:?}");
        assert!(icon.is_none_or(|name| sources.join(format!("{name}.pcraft")).is_file()), "{id}: {icon:?} was not drawn");
    }
}

/// Covers DEBUGRUN-034 and AGENTS.md rule 30: Set Next Statement, which the debugger cannot do, is there as not implemented with what it takes, and
/// changes nothing when it runs.
#[test]
fn run_when_set_next_statement_runs_should_say_that_it_is_not_implemented() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let _program = debugging.start_paused().expect("the program pauses");
    let id = "debug.set-next-statement";
    let before = debugging.look();

    // Act
    let outcome = debugging.shell.run_with(id, &CommandArguments::default().with("file", "Cart.cs").with("line", "3"));

    // Assert
    let command = debugging.shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id))).expect("the command is registered");
    assert_eq!(command.parameters.iter().map(|parameter| parameter.name).collect::<Vec<_>>(), ["file", "line"]);
    assert!(matches!(outcome, CommandOutcome::NotImplemented { .. }), "{outcome:?}");
    assert_eq!(debugging.look(), before);
}
