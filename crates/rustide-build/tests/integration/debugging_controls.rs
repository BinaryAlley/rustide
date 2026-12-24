//! Behavior tests for what the main toolbar shows of a debugging session, and for what waits until a session has ended: the session's controls, what Start is
//! called, and the builds, the configuration boxes and the start controls; and for the arrangement of the tool windows that a session has
//! (specs/debugger/running-and-stepping.md, DEBUGRUN-002, DEBUGRUN-003, DEBUGRUN-010, DEBUGRUN-012 and the edge cases; specs/build/start-toolbar.md,
//! STARTBAR-006).

use std::path::Path;

use rustide_commands::{CommandArguments, CommandId, CommandOutcome};
use rustide_debug_adapter::{AdapterRequest, fixtures::FakeDebugAdapter};
use rustide_user_interface::CommandDispatcher;
use serde_json::{Value, json};

use crate::{
    build_shell::{BUILD_SOLUTION, BuildShell},
    debugging_shell::{BREAK_ALL, CONTINUE, DebuggingShell, SESSION_COMMANDS, START, STEP_INTO, STEP_OUT, STEP_OVER, STOP_DEBUGGING, asked_of_debugger},
    stand_in_windows::{OUTPUT, add_windows},
};

/// The last of the start controls, right of which the controls of a session stand.
const LINKED_BROWSERS: &str = "debug.refresh-linked-browsers";

/// The command that starts the startup project without the debugger.
const START_WITHOUT_DEBUGGING: &str = "debug.start-without-debugging";

/// The command that brings the next statement into view.
const SHOW_NEXT_STATEMENT: &str = "debug.show-next-statement";

/// The command that opens the list of Start.
const START_LIST: &str = "debug.start-list";

/// The controls of a session on the toolbar, left to right, with `None` for a separator: the command, the tooltip, and whether the command does something
/// already (DEBUGRUN-010).
const CONTROLS: [Option<(&str, &str, bool)>; 10] = [
    Some((BREAK_ALL, "Break All (Ctrl+Alt+Break)", true)),
    Some((STOP_DEBUGGING, "Stop Debugging (Shift+F5)", true)),
    Some(("debug.restart", "Restart (Ctrl+Shift+F5)", false)),
    None,
    Some((SHOW_NEXT_STATEMENT, "Show Next Statement (Alt+Num *)", true)),
    Some((STEP_INTO, "Step Into (F11)", true)),
    Some((STEP_OVER, "Step Over (F10)", true)),
    Some((STEP_OUT, "Step Out (Shift+F11)", true)),
    None,
    Some(("debug.show-threads-in-source", "Show Threads in Source", false)),
];

/// The controls of a session that do something already, and whether each is enabled in each state of a session (DEBUGRUN-010).
const ENABLED_CONTROLS: [(&str, [(&str, bool); 6]); 3] = [
    ("starting", [(BREAK_ALL, false), (STOP_DEBUGGING, true), (SHOW_NEXT_STATEMENT, false), (STEP_INTO, false), (STEP_OVER, false), (STEP_OUT, false)]),
    ("running", [(BREAK_ALL, true), (STOP_DEBUGGING, true), (SHOW_NEXT_STATEMENT, false), (STEP_INTO, false), (STEP_OVER, false), (STEP_OUT, false)]),
    ("paused", [(BREAK_ALL, false), (STOP_DEBUGGING, true), (SHOW_NEXT_STATEMENT, true), (STEP_INTO, true), (STEP_OVER, true), (STEP_OUT, true)]),
];

/// The boxes and start controls that cannot be used during a session (DEBUGRUN-012, STARTBAR-006).
const DIMMED_DURING_A_SESSION: [&str; 4] = ["build.set-configuration", "build.set-platform", "debug.select-startup-item", START_WITHOUT_DEBUGGING];

/// Shows and hides the controls of a session, from View > Toolbars > Debug (MENUBAR-054).
const TOOLBAR_DEBUG: &str = "view.toolbar-debug";

/// Returns the rows of the menu or submenu `label` in `entries`, the menus or the rows of one, or null when there is none.
fn menu_rows(entries: &Value, label: &str) -> Value {
    entries.as_array().into_iter().flatten().find(|entry| entry["label"] == label).map_or(Value::Null, |entry| entry["rows"].clone())
}

/// Returns the main toolbar as the state `shell.toolbar` lists it.
fn toolbar(shell: &BuildShell) -> Vec<Value> {
    shell.state("shell.toolbar").as_array().cloned().unwrap_or_default()
}

/// Returns the toolbar entry of `command`, or null when the toolbar has none.
fn toolbar_entry(shell: &BuildShell, command: &str) -> Value {
    toolbar(shell).into_iter().find(|entry| entry.get("command") == Some(&json!(command))).unwrap_or_default()
}

/// Returns the commands of the toolbar's entries that are controls of a session.
fn shown_controls(shell: &BuildShell) -> Vec<String> {
    let controls: Vec<&str> = CONTROLS.iter().flatten().map(|(command, _, _)| *command).collect();
    let shown = toolbar(shell).into_iter().filter_map(|entry| entry.get("command").and_then(Value::as_str).map(str::to_owned));
    shown.filter(|command| controls.contains(&command.as_str())).collect()
}

/// Returns how the toolbar entries right of the start controls differ from the controls of a session, one line for each difference.
fn control_differences(shell: &BuildShell) -> Vec<String> {
    let entries = toolbar(shell);
    let after_start_controls =
        entries.iter().position(|entry| entry.get("command") == Some(&json!(LINKED_BROWSERS))).map_or(entries.len(), |index| index.saturating_add(2));
    let shown: Vec<&Value> = entries.iter().skip(after_start_controls).take(CONTROLS.len()).collect();
    let wrong = shown.iter().zip(CONTROLS).enumerate().filter(|(_, (entry, expected))| match expected {
        None => ***entry != json!({ "kind": "separator" }),
        Some((command, tooltip, is_implemented)) => {
            let told = ["kind", "command", "tooltip", "isImplemented"].map(|name| entry.get(name).cloned().unwrap_or_default());
            told != [json!("button"), json!(command), json!(tooltip), json!(is_implemented)]
        }
    });
    let count = (shown.len() != CONTROLS.len()).then(|| format!("there are {} entries right of the start controls, not {}", shown.len(), CONTROLS.len()));
    wrong.map(|(index, (entry, expected))| format!("entry {index}: {entry} is not {expected:?}")).chain(count).collect()
}

/// Covers DEBUGRUN-010 and DEBUGRUN-002: the controls of a session stand right of the start controls, in the order of the table and with separators between
/// their groups, from the moment the session begins, also while it is starting. Those of a later stage are marked as not implemented. Each of the others is
/// enabled when its command is.
#[test]
fn session_controls_when_there_is_a_session_should_stand_right_of_the_start_controls() {
    for (state, enabled) in ENABLED_CONTROLS {
        // Arrange
        let (debugging, _program) = DebuggingShell::in_state(state).expect("the session gets into the state");

        // Act
        let differences = control_differences(&debugging.shell);
        let shown_enabled = enabled.map(|(command, _)| (command, toolbar_entry(&debugging.shell, command).get("isEnabled").and_then(Value::as_bool)));

        // Assert
        assert!(differences.is_empty(), "{state}:\n{}", differences.join("\n"));
        assert_eq!(shown_enabled, enabled.map(|(command, is_enabled)| (command, Some(is_enabled))), "{state}");
    }
}

/// Covers DEBUGRUN-010: without a session the toolbar has none of the controls of a session, before the first one and again when one has ended.
#[test]
fn session_controls_when_there_is_no_session_should_not_be_on_the_toolbar() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");

    // Act
    let before = shown_controls(&debugging.shell);
    let _program = debugging.start_running().expect("the program runs");
    let during = shown_controls(&debugging.shell);
    debugging.shell.run(STOP_DEBUGGING);
    let has_ended = debugging.wait_for_session("stopped");
    let afterwards = shown_controls(&debugging.shell);

    // Assert
    assert!(has_ended, "the session goes on: {}", debugging.session());
    assert_eq!(during.len(), CONTROLS.iter().flatten().count(), "during a session: {during:?}");
    assert_eq!((before, afterwards), (Vec::new(), Vec::new()));
}

/// Covers MENUBAR-054: during a session the row Debug of View > Toolbars has a check mark, and choosing it hides the controls of the session and shows them
/// again.
#[test]
fn run_when_the_toolbar_debug_is_chosen_during_a_session_should_hide_the_controls_and_show_them_again() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let _program = debugging.start_running().expect("the program runs");
    let read = || {
        let toolbars = menu_rows(&menu_rows(&debugging.shell.state("shell.menus"), "View"), "Toolbars");
        let row = toolbars.as_array().into_iter().flatten().find(|row| row["command"] == TOOLBAR_DEBUG).cloned().unwrap_or_default();
        (row["isEnabled"].clone(), row["isChecked"].clone(), shown_controls(&debugging.shell).len())
    };

    // Act
    let at_first = read();
    let hiding = debugging.shell.run(TOOLBAR_DEBUG);
    let hidden = read();
    let showing = debugging.shell.run(TOOLBAR_DEBUG);
    let again = read();

    // Assert
    assert_eq!((hiding, showing), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(at_first, (json!(true), json!(true), CONTROLS.iter().flatten().count()));
    assert_eq!(hidden, (json!(true), json!(false), 0));
    assert_eq!(again, at_first);
}

/// Covers DEBUGRUN-002 and DEBUGRUN-075: the Start button reads Continue while the session is paused, in its text and in its tooltip, and Start otherwise.
#[test]
fn start_button_when_the_session_is_paused_should_read_continue() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let read = || {
        let entry = toolbar_entry(&debugging.shell, START);
        ["text", "tooltip"].map(|name| entry.get(name).and_then(Value::as_str).unwrap_or_default().to_owned())
    };

    // Act
    let at_rest = read();
    let _program = debugging.start_paused().expect("the program pauses");
    let while_paused = read();
    debugging.shell.run(STOP_DEBUGGING);
    let has_ended = debugging.wait_for_session("stopped");
    let afterwards = read();

    // Assert
    assert!(has_ended, "the session goes on: {}", debugging.session());
    assert_eq!(while_paused, ["Continue", "Continue (F5)"]);
    assert_eq!(at_rest, ["Start", "Start (F5)"]);
    assert_eq!(afterwards, at_rest);
}

/// Covers the edge case "Building during a session" of specs/debugger/running-and-stepping.md: while there is a session, Build Solution is dimmed, fails
/// when it is run, says that a program is being debugged, and builds nothing. When the session has ended it is enabled again.
#[test]
fn build_solution_when_a_program_is_being_debugged_should_fail_and_build_nothing() {
    for state in ["starting", "running", "paused"] {
        // Arrange
        let (debugging, _program) = DebuggingShell::in_state(state).expect("the session gets into the state");
        let before = debugging.look();

        // Act
        let is_enabled = debugging.shell.is_enabled(BUILD_SOLUTION);
        let outcome = debugging.shell.run(BUILD_SOLUTION);
        debugging.shell.settle();
        let after = debugging.look();
        debugging.shell.run(STOP_DEBUGGING);
        let has_ended = debugging.wait_for_session("stopped");

        // Assert
        assert!(!is_enabled, "{state}: Build Solution is enabled");
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if message.contains("debugged")), "{state}: {outcome:?}");
        assert_eq!(after, before, "{state}");
        assert!(debugging.shell.host.try_next_start().is_none(), "{state}: a process was started to build");
        assert!(has_ended && debugging.shell.is_enabled(BUILD_SOLUTION), "{state}: Build Solution stays dimmed after the session: {}", debugging.session());
    }
}

/// Covers DEBUGRUN-012 and STARTBAR-006: during a session the configuration box, the platform box, the startup item and Start Without Debugging are dimmed.
/// Choosing a configuration and starting without the debugger fail, say that a program is being debugged, and change nothing. When the session has ended
/// they work again.
#[test]
fn configuration_boxes_and_start_controls_when_a_program_is_being_debugged_should_be_dimmed() {
    for state in ["starting", "running", "paused"] {
        // Arrange
        let (debugging, _program) = DebuggingShell::in_state(state).expect("the session gets into the state");
        let shell = &debugging.shell;
        let enabled = || DIMMED_DURING_A_SESSION.map(|command| toolbar_entry(shell, command).get("isEnabled").and_then(Value::as_bool));
        let release = CommandArguments::default().with("name", "Release");
        let before = (debugging.look(), shell.state("build.configurations"));

        // Act
        let during = enabled();
        let chosen = shell.run_with("build.set-configuration", &release);
        let started = shell.run(START_WITHOUT_DEBUGGING);
        shell.settle();
        let after = (debugging.look(), shell.state("build.configurations"));
        shell.run(STOP_DEBUGGING);
        let has_ended = debugging.wait_for_session("stopped");
        let afterwards = enabled();
        let chosen_afterwards = shell.run_with("build.set-configuration", &release);

        // Assert
        assert_eq!(during, [Some(false); 4], "{state}: {DIMMED_DURING_A_SESSION:?}");
        assert!(matches!(&chosen, CommandOutcome::Failed { message } if message.contains("debugged")), "{state}: {chosen:?}");
        assert!(matches!(&started, CommandOutcome::Failed { message } if message.contains("debugged")), "{state}: {started:?}");
        assert_eq!(after, before, "{state}");
        assert!(shell.host.try_next_start().is_none(), "{state}: a process was started to build");
        assert!(has_ended, "{state}: the session goes on: {}", debugging.session());
        assert_eq!(afterwards, [Some(true); 4], "{state}: after the session");
        assert_eq!(chosen_afterwards, CommandOutcome::Completed, "{state}");
    }
}

/// Covers DEBUGRUN-012 and STARTBAR-021: the list of Start opens during a session too. Its first row is the command of Start, which reads Continue and is
/// enabled while the program is paused, and reads Start and is dimmed while it runs. During a session the list has the row of the startup project's debug
/// properties too, which does nothing yet.
#[test]
fn start_list_when_there_is_a_session_should_open_and_call_its_first_row_as_start_is_called() {
    for (state, label, is_enabled) in [("paused", "Continue", true), ("running", "Start", false)] {
        // Arrange
        let (debugging, _program) = DebuggingShell::in_state(state).expect("the session gets into the state");
        let shell = &debugging.shell;

        // Act
        let can_open = shell.is_enabled(START_LIST);
        let opened = shell.run(START_LIST);
        let entry = toolbar_entry(shell, START);
        let closed = shell.run("debug.close-start-list");

        // Assert
        assert!(can_open, "{state}: the list of Start does not open");
        assert_eq!((opened, closed), (CommandOutcome::Completed, CommandOutcome::Completed), "{state}");
        assert_eq!(entry.pointer("/dropDown/isOpen"), Some(&json!(true)), "{state}");
        let rows = entry.pointer("/dropDown/rows").and_then(Value::as_array).cloned().unwrap_or_default();
        let commands: Vec<&str> = rows.iter().filter_map(|row| row.get("command").and_then(Value::as_str)).collect();
        assert_eq!(commands, [START, "debug.debug-properties", "solution-explorer.configure-startup-projects"], "{state}");
        let properties = rows.iter().find(|row| row.get("command") == Some(&json!("debug.debug-properties"))).cloned().unwrap_or_default();
        assert_eq!((properties.get("label"), properties.get("isImplemented")), (Some(&json!("Zeta Debug Properties")), Some(&json!(false))), "{state}");
        let first = rows.first().cloned().unwrap_or_default();
        assert_eq!((first.get("label"), first.get("isEnabled")), (Some(&json!(label)), Some(&json!(is_enabled))), "{state}");
    }
}

/// Covers DEBUGRUN-075 and AGENTS.md rule 30: a command that the session does not take fails and says which command did nothing. Continue, run again
/// before the debugger has answered the first one, asks the debugger nothing more.
#[test]
fn continue_when_the_debugger_has_not_answered_the_first_one_should_fail_and_ask_nothing_more() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.leave_unanswered("continue");
    let debugging = DebuggingShell::with_debugger(fake_adapter).expect("the shell can be set up");
    let program = debugging.start_paused().expect("the program pauses");
    let resumes = || asked_of_debugger(Some(&program)).into_iter().filter(|request| matches!(request, AdapterRequest::Resume { .. })).count();

    // Act
    let first = debugging.shell.run(CONTINUE);
    let is_asked = debugging.shell.wait_until_shown(|_| resumes() == 1);
    let second = debugging.shell.run(CONTINUE);
    debugging.shell.settle();

    // Assert
    assert!(is_asked, "the debugger was not asked: {program:?}");
    assert_eq!(first, CommandOutcome::Completed);
    assert!(matches!(&second, CommandOutcome::Failed { message } if message.starts_with("Continue ")), "{second:?}");
    assert_eq!(resumes(), 1, "the debugger was asked again: {program:?}");
}

/// Covers DEBUGRUN-010, DEBUGRUN-075 and AGENTS.md rule 16: each command of a session has an icon that was drawn. Start and Continue share theirs, since
/// they are one button.
#[test]
fn session_commands_when_registered_should_name_icons_that_were_drawn() {
    // Arrange
    let shell = BuildShell::new().expect("the shell can be set up");
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/source");

    // Act
    let icons = SESSION_COMMANDS.map(|id| shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id))).and_then(|command| command.icon));

    // Assert
    for (id, icon) in SESSION_COMMANDS.into_iter().zip(icons) {
        assert!(icon.is_some_and(|name| sources.join(format!("{name}.pcraft")).is_file()), "{id}: {icon:?} was not drawn");
    }
    let [start, resume, ..] = icons;
    assert_eq!(start, resume, "Start and Continue are one button");
}

/// Covers DEBUGRUN-003: a session has an arrangement of tool windows of its own, so a window that the user closes during a session is there again when the
/// session has ended, and is closed again in the next session.
#[test]
fn close_tool_window_when_there_is_a_session_should_close_it_in_the_arrangement_of_sessions_only() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    add_windows(&debugging.shell).expect("the windows can be added");
    let is_open = || debugging.shell.context.read(|app| debugging.shell.docking.read(app).layout().is_open(OUTPUT));
    let _program = debugging.start_running().expect("the program runs");
    let at_first = is_open();

    // Act
    debugging.shell.run_with("window.close-tool-window", &CommandArguments::default().with("toolWindow", OUTPUT.as_str()));
    let when_closed = is_open();
    debugging.shell.run(STOP_DEBUGGING);
    let has_ended = debugging.wait_for_session("stopped");
    let after_the_session = is_open();
    let _next_program = debugging.start_running().expect("the program runs again");
    let in_the_next_session = is_open();

    // Assert
    assert!(has_ended, "the session goes on: {}", debugging.session());
    assert_eq!((at_first, when_closed), (true, false), "the window is there in a session and can be closed");
    assert_eq!((after_the_session, in_the_next_session), (true, false), "after the session, and in the next one");
}
