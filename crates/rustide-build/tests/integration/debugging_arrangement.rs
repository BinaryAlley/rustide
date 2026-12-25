//! Behavior tests for when the arrangement of tool windows that belongs to debugging sessions is in force, and for what it begins with
//! (specs/debugger/running-and-stepping.md, DEBUGRUN-003; specs/shell/docking.md, DOCK-064).

use rustide_commands::{CommandArguments, CommandOutcome};
use rustide_user_interface::{Setting, SettingsRegistry, ToolWindowId};
use serde_json::{Value, json};

use crate::{
    build_shell::BuildShell,
    debugging_shell::{DebuggingShell, START, STOP_DEBUGGING},
    stand_in_windows::{CALL_STACK, DIAGNOSTIC_TOOLS, ERROR_LIST, EXPLORER, OUTPUT, add_diagnostic_tools, add_windows, is_in_sight, window_in_use},
};

/// Returns the name of the arrangement in force, as agents read it.
fn arrangement(shell: &BuildShell) -> Value {
    shell.state("shell.docking").get("arrangement").cloned().unwrap_or_else(|| json!("no such entry"))
}

/// Returns whether the window `id` is open.
fn is_open(shell: &BuildShell, id: ToolWindowId) -> bool {
    shell.context.read(|app| shell.docking.read(app).layout().is_open(id))
}

/// Covers DEBUGRUN-003 with DEBUGRUN-076: the arrangement of sessions is in force from the beginning of a session to its end, whatever its state is, and stays
/// so when the program pauses and runs on.
#[test]
fn arrangement_when_there_is_a_session_should_be_that_of_sessions_until_it_has_ended() {
    for state in ["starting", "running", "paused"] {
        // Arrange
        let (debugging, _program) = DebuggingShell::in_state(state).expect("the session gets into the state");

        // Act
        let during = arrangement(&debugging.shell);
        debugging.shell.run(STOP_DEBUGGING);
        let has_ended = debugging.wait_for_session("stopped");

        // Assert
        assert!(has_ended, "{state}: the session goes on: {}", debugging.session());
        assert_eq!((during, arrangement(&debugging.shell)), (json!("debugging"), Value::Null), "{state}");
    }
}

/// Covers DEBUGRUN-003: a pause is no reason to switch, so what the user closes while the program runs stays closed when it pauses.
#[test]
fn close_tool_window_when_the_program_pauses_afterwards_should_stay_closed() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    add_windows(&debugging.shell).expect("the windows can be added");
    let program = debugging.start_running().expect("the program runs");

    // Act
    let closed = debugging.shell.run_with("window.close-tool-window", &CommandArguments::default().with("toolWindow", OUTPUT.as_str()));
    program.pause("breakpoint");
    let is_paused = debugging.wait_for_pause(1);

    // Assert
    assert!(is_paused, "the program does not pause: {}", debugging.session());
    assert_eq!((closed, is_open(&debugging.shell, OUTPUT)), (CommandOutcome::Completed, false));
}

/// Covers DEBUGRUN-003 with DEBUGRUN-085: neither the build of a start nor a start that is given up before there is a session switches to the arrangement of
/// sessions.
#[test]
fn arrangement_when_a_start_is_given_up_should_stay_the_usual_one() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    debugging.fake_adapter.leave_unanswered("initialize");
    let usual = debugging.shell.state("shell.docking");

    // Act
    let (_outcome, _program) = debugging.start_with(START).expect("the debugger is started");
    let while_starting = debugging.shell.state("shell.docking");
    let stopped = debugging.shell.run(STOP_DEBUGGING);

    // Assert
    assert_eq!(arrangement(&debugging.shell), Value::Null);
    assert_eq!((stopped, while_starting), (CommandOutcome::Completed, usual.clone()));
    assert_eq!(debugging.shell.state("shell.docking"), usual);
}

/// Covers DIAGTOOLS-001 and DIAGTOOLS-002 with DEBUGRUN-003: the first session opens Diagnostic Tools by itself and its end takes it away. Once the user has
/// closed it in a session, no later one opens it, until the user shows it again.
#[test]
fn diagnostic_tools_when_sessions_begin_should_open_until_the_user_closes_it() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let shell = &debugging.shell;
    add_windows(shell).expect("the windows can be added");
    add_diagnostic_tools(shell).expect("the window can be added");
    let close = || shell.run_with("window.close-tool-window", &CommandArguments::default().with("toolWindow", DIAGNOSTIC_TOOLS.as_str()));
    let show = || shell.run("view.diagnostic-tools");
    let keep = || CommandOutcome::Completed;
    let changes: [(&str, &dyn Fn() -> CommandOutcome, bool); 4] =
        [("first", &keep, true), ("second", &close, true), ("third", &show, false), ("fourth", &keep, true)];
    for (session, change, expected) in changes {
        let before = is_open(shell, DIAGNOSTIC_TOOLS);

        // Act
        let _program = debugging.start_running().expect("the program runs");
        let during = is_open(shell, DIAGNOSTIC_TOOLS);
        let outcome = change();
        shell.run(STOP_DEBUGGING);
        let has_ended = debugging.wait_for_session("stopped");

        // Assert
        assert!(has_ended, "{session}: the session goes on: {}", debugging.session());
        assert_eq!(outcome, CommandOutcome::Completed, "{session}");
        assert_eq!((before, during, is_open(shell, DIAGNOSTIC_TOOLS)), (false, expected, false), "{session}");
    }
}

/// Covers DEBUGRUN-003 and DEBUGRUN-110: the first session opens the Call Stack, which was closed, and it is closed again after the session.
#[test]
fn call_stack_when_it_is_closed_before_the_first_session_should_be_open_during_it() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    add_windows(&debugging.shell).expect("the windows can be added");
    let before = is_open(&debugging.shell, CALL_STACK);

    // Act
    let _program = debugging.start_running().expect("the program runs");
    let during = is_open(&debugging.shell, CALL_STACK);
    debugging.shell.run(STOP_DEBUGGING);
    let has_ended = debugging.wait_for_session("stopped");

    // Assert
    assert!(has_ended, "the session goes on: {}", debugging.session());
    assert_eq!((before, during, is_open(&debugging.shell, CALL_STACK)), (false, true, false));
}

/// Covers DEBUGRUN-003: the first session has the windows that the user has open, and the Output window, which was closed, behind the tab in view. The user
/// goes on working where they were, and after the session the Output window is closed as before.
#[test]
fn output_window_when_it_is_closed_before_the_first_session_should_be_open_during_it() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let shell = &debugging.shell;
    add_windows(shell).expect("the windows can be added");
    // Otherwise the build of the start opens it before there is a session.
    let bringing_forward = Setting { name: "build.show-output-window-on-start", default: Value::Null, description: "The test's own view of it." };
    shell.context.update(|app| SettingsRegistry::set(app, &bringing_forward, json!(false)));
    shell.run_with("window.close-tool-window", &CommandArguments::default().with("toolWindow", OUTPUT.as_str()));
    let before = is_open(shell, OUTPUT);

    // Act
    let _program = debugging.start_running().expect("the program runs");
    let during = is_open(shell, OUTPUT);
    let seen = [ERROR_LIST, EXPLORER, OUTPUT].map(|id| is_in_sight(shell, id));
    let in_use = window_in_use(shell);
    shell.run(STOP_DEBUGGING);
    let has_ended = debugging.wait_for_session("stopped");

    // Assert
    assert!(has_ended, "the session goes on: {}", debugging.session());
    assert_eq!((before, during, is_open(shell, OUTPUT)), (false, true, false));
    assert_eq!((seen, in_use), ([true, true, false], Some(EXPLORER)));
}
