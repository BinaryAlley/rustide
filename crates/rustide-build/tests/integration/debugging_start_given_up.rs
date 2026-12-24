//! Behavior tests for Stop Debugging while the debugger is still being started and there is no session yet (specs/debugger/running-and-stepping.md,
//! DEBUGRUN-085): when it is enabled, what becomes of the start, and what an agent needs for it.

use gpui::Focusable as _;
use rustide_commands::CommandOutcome;
use rustide_debug_adapter::{AdapterRequest, fixtures::FakeDebuggedProgram};
use rustide_host_protocol::BuildOutcome;
use rustide_user_interface::MainWindow;
use serde_json::{Value, json};

use crate::debugging_shell::{DebuggingShell, START, STEP_INTO, STOP_DEBUGGING, is_refused};

/// Starts the startup item with the command `start`, whose debugger is started and never answers, and returns the program of that debugger.
fn start_without_an_answer(debugging: &DebuggingShell, start: &'static str) -> Result<FakeDebuggedProgram, String> {
    debugging.fake_adapter.leave_unanswered("initialize");
    let (_, program) = debugging.start_with(start)?;
    let is_asked = program.wait_for_request(|request| matches!(request, AdapterRequest::Initialize { .. })).is_some();
    if is_asked { Ok(program) } else { Err("the debugger was not asked for its first answer".to_owned()) }
}

/// Returns whether Stop Debugging can run, and whether its row in the Debug menu is enabled; `None` while the menu has no such row.
fn stop_controls(debugging: &DebuggingShell) -> (bool, Option<bool>) {
    let menus = debugging.shell.state("shell.menus");
    let rows = menus.as_array().into_iter().flatten().filter_map(|menu| menu.get("rows").and_then(Value::as_array)).flatten();
    let row = rows.into_iter().find(|row| row.get("command") == Some(&json!(STOP_DEBUGGING)));
    (debugging.shell.is_enabled(STOP_DEBUGGING), row.and_then(|found| found.get("isEnabled")).and_then(Value::as_bool))
}

/// Covers DEBUGRUN-085, DEBUGRUN-013 and DEBUGRUN-075: Stop Debugging is enabled, and in the Debug menu, from the moment the debugger is being started. While
/// the solution is still being built for the start it is not: run all the same, it fails, names the state and changes nothing. After it has given the start
/// up there is nothing left to stop.
#[test]
fn stop_debugging_when_the_debugger_is_being_started_should_be_enabled_and_not_before() {
    for start in [START, STEP_INTO] {
        // Arrange
        let debugging = DebuggingShell::new().expect("the shell can be set up");
        debugging.fake_adapter.leave_unanswered("initialize");
        let at_rest = stop_controls(&debugging);

        // Act
        let outcome = debugging.shell.run(start);
        let mut build = debugging.started_build(&outcome).expect("the start builds first");
        let (while_building, before) = (stop_controls(&debugging), (debugging.session(), debugging.starts()));
        let too_early = debugging.shell.run(STOP_DEBUGGING);
        let after = (debugging.session(), debugging.starts(), debugging.fake_adapter.start_count());
        build.send_response(BuildOutcome::Succeeded, [1, 0, 2, 0]).expect("the engine reads");
        let is_starting = debugging.wait_for_start("starting");
        let (while_starting, session) = (stop_controls(&debugging), debugging.session());
        debugging.shell.run(STOP_DEBUGGING);
        let afterwards = stop_controls(&debugging);

        // Assert
        assert_eq!((at_rest, while_building), ((false, None), (false, None)), "{start}: there is no debugger to stop yet");
        assert!(matches!(&too_early, CommandOutcome::Failed { message } if message.contains("stopped")), "{start}: {too_early:?}");
        assert_eq!(after, (before.0, before.1, 0), "{start}: the command changed something though it failed");
        assert!(is_starting, "{start}: the debugger is not started: {}", debugging.newest_start());
        assert_eq!((while_starting, session), ((true, Some(true)), json!({ "state": "stopped" })), "{start}");
        assert_eq!(afterwards, (false, None), "{start}: there is nothing left to stop");
    }
}

/// Covers DEBUGRUN-085, DEBUGRUN-076 and DEBUGRUN-077: Stop Debugging gives the start up at once. The start is not started, because it was stopped; the
/// debugger is gone and was never handed the program; `debug.session` is as it was before the start; no question is open and nothing reads as an error; and the
/// next start can begin right away.
#[test]
fn stop_debugging_when_the_debugger_has_not_answered_should_give_the_start_up_without_an_error() {
    for has_debugged_before in [false, true] {
        // Arrange
        let debugging = DebuggingShell::new().expect("the shell can be set up");
        if has_debugged_before {
            debugging.start_running().expect("the program runs").exit(0);
            assert!(debugging.wait_for_session("stopped"), "the first session goes on: {}", debugging.session());
        }
        let before = debugging.session();
        let program = start_without_an_answer(&debugging, START).expect("the debugger is started");

        // Act
        let outcome = debugging.shell.run(STOP_DEBUGGING);

        // Assert
        let case = format!("debugged before: {has_debugged_before}");
        let start = debugging.newest_start();
        assert_eq!((outcome, start.get("state")), (CommandOutcome::Completed, Some(&json!("notStarted"))), "{case}: {start}");
        assert!(start.get("reason").and_then(Value::as_str).is_some_and(|reason| reason.contains("stopped")), "{case}: {start}");
        assert_eq!((debugging.is_starting(), debugging.shell.is_enabled(START)), (Some(false), true), "{case}: the next start cannot begin");
        assert_eq!(debugging.shell.state("shell.question").get("id").and_then(Value::as_u64), None, "{case}: a question is open");
        let output = debugging.shell.state("output.text");
        let kinds: Vec<&Value> = output.get("lines").and_then(Value::as_array).into_iter().flatten().filter_map(|line| line.get("kind")).collect();
        assert!(!kinds.is_empty() && !kinds.contains(&&json!("error")), "{case}: the output tells of an error: {output}");
        assert!(program.take_over().is_none_or(|mut process| process.wait_until_closed()), "{case}: the debugger is still there");
        assert!(!program.requests().iter().any(|request| matches!(request, AdapterRequest::Launch(_))), "{case}: the debugger was handed the program");
        debugging.shell.settle();
        assert_eq!((debugging.session(), debugging.newest_start()), (before, start), "{case}: something changed later, or a session has ended");
        assert!(start_without_an_answer(&debugging, START).is_ok(), "{case}: the next start does not begin");
    }
}

/// Covers DEBUGRUN-085: the shortcut of Stop Debugging gives the start up as the command does.
#[test]
fn stop_debugging_when_its_shortcut_is_pressed_while_the_debugger_is_being_started_should_give_the_start_up() {
    // Arrange
    let mut debugging = DebuggingShell::new().expect("the shell can be set up");
    let mut window = debugging.shell.open_window();
    window.update(|opened, app| {
        opened.activate_window();
        let main_window = opened.root::<MainWindow>().flatten().expect("the window shows the main window");
        let focus_handle = main_window.focus_handle(app);
        opened.focus(&focus_handle, app);
    });
    let _program = start_without_an_answer(&debugging, START).expect("the debugger is started");

    // Act
    window.simulate_keystrokes("shift-f5");
    window.run_until_parked();

    // Assert
    assert_eq!(debugging.newest_start().get("state"), Some(&json!("notStarted")), "{}", debugging.newest_start());
}

/// Covers DEBUGRUN-085 with DEBUGRUN-078: an agent gives a start up only with Run Programs. Without it the command is refused and the start goes on.
#[test]
fn stop_debugging_when_an_agent_runs_it_while_the_debugger_is_being_started_should_need_run_programs() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let _program = start_without_an_answer(&debugging, START).expect("the debugger is started");
    let before = debugging.look();

    // Act
    let refused = debugging.run_as_agent(STOP_DEBUGGING);
    let after_the_refusal = debugging.look();
    let allowed = debugging.run_as_allowed_agent(STOP_DEBUGGING);

    // Assert
    assert!(is_refused(&refused), "{refused:?}");
    assert_eq!(after_the_refusal, before, "the refused command changed something");
    assert_eq!((allowed, debugging.newest_start().get("state")), (CommandOutcome::Completed, Some(&json!("notStarted"))));
}
