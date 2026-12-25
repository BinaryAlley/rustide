//! Behavior tests for what the states tell of a debugging session and of its start, with builds that the test plays and a debugger that answers by itself
//! (specs/debugger/running-and-stepping.md, DEBUGRUN-076 and DEBUGRUN-077).

use std::{collections::BTreeSet, path::Path};

use gpui::App;
use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_debug_adapter::fixtures::FakeDebugAdapter;
use rustide_host_protocol::BuildOutcome;
use rustide_user_interface::{CommandDispatcher, READ_PROGRAM_OUTPUT, StateRegistry};
use serde_json::{Value, json};

use crate::{
    debugging_shell::{DEBUGGED_PROCESS_ID, DebuggingShell, MAIN_THREAD, START, launch_of},
    startup_item::path_text,
};

/// Returns what the state `debug.session` tells of the session of start 1 while its program runs, after `pause_count` pauses: the start, what was started,
/// and the process as the debugger told it, with the name that `session` gives it.
fn running_session(debugging: &DebuggingShell, session: &Value, pause_count: u64) -> Value {
    json!({
        "state": "running",
        "startNumber": 1,
        "project": path_text(&debugging.shell, "Zeta/Zeta.csproj"),
        "name": "Zeta",
        "processId": DEBUGGED_PROCESS_ID,
        "processName": session.get("processName").cloned().unwrap_or_default(),
        "pauseCount": pause_count,
    })
}

/// Returns the string `name` of `value`, or an empty one when it has none.
fn text_of(value: &Value, name: &str) -> String {
    value.get(name).and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Covers DEBUGRUN-076: without a session and before any, the state says that the session is stopped, and nothing else.
#[test]
fn session_when_nothing_was_debugged_should_be_stopped_and_tell_nothing_else() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");

    // Act
    let session = debugging.session();

    // Assert
    assert_eq!(session, json!({ "state": "stopped" }));
}

/// Covers DEBUGRUN-076 and DEBUGRUN-077: while the program runs, the state tells the start, what was started and the process that the debugger told, and
/// nothing of a pause; the start is running with the process of the debugged program, which the debugger started and nothing else.
#[test]
fn session_when_the_program_runs_should_tell_its_start_and_the_process_of_the_debugger() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");

    // Act
    let program = debugging.start_running().expect("the program runs");

    // Assert
    let session = debugging.session();
    assert_eq!(session, running_session(&debugging, &session, 0));
    let launched = launch_of(&program).expect("the debugger was asked to launch a program").program;
    let process_name = text_of(&session, "processName");
    assert!(!process_name.is_empty() && Path::new(&launched).ends_with(&process_name), "the process is the launched program: {process_name}, {launched}");
    let start = debugging.newest_start();
    assert_eq!((start.get("number"), start.get("withDebugger"), start.get("state")), (Some(&json!(1)), Some(&json!(true)), Some(&json!("running"))));
    assert_eq!((start.get("processId"), start.get("exitCode"), start.get("reason")), (Some(&json!(DEBUGGED_PROCESS_ID)), None, None));
    assert_eq!(debugging.is_starting(), Some(false));
    assert!(debugging.starter.asked().is_empty(), "the debugger starts the program itself, so the process is the one that it told");
}

/// Covers DEBUGRUN-076 and DEBUGRUN-077: while the program is paused, the state tells why, in which thread and how often it has paused, and what the debugger
/// says more only when it says more; the start stays running.
#[test]
fn session_when_the_program_pauses_should_tell_the_reason_the_thread_and_the_count() {
    for (reason, text) in [("breakpoint", None), ("exception", Some("System.InvalidOperationException"))] {
        // Arrange
        let debugging = DebuggingShell::new().expect("the shell can be set up");
        let program = debugging.start_running().expect("the program runs");

        // Act
        match text {
            Some(text) => program.pause_saying(reason, text),
            None => program.pause(reason),
        }
        let has_paused = debugging.wait_for_pause(1);

        // Assert
        assert!(has_paused, "{reason}: the session does not pause: {}", debugging.session());
        let session = debugging.session();
        let mut expected = running_session(&debugging, &session, 1);
        expected["state"] = json!("paused");
        expected["pauseReason"] = json!(reason);
        expected["pausedThread"] = json!(MAIN_THREAD);
        if let Some(text) = text {
            expected["pauseText"] = json!(text);
        }
        assert_eq!(session, expected, "{reason}");
        assert_eq!(debugging.newest_start().get("state"), Some(&json!("running")), "{reason}: the start runs while its session is paused");
    }
}

/// Covers DEBUGRUN-076 and DEBUGRUN-077: from the moment the program is handed to the debugger until the debugger says that it runs, the session and its
/// start are starting, and nothing tells a process or a pause that the debugger has not told.
#[test]
fn session_when_the_debugger_has_not_said_that_the_program_runs_should_be_starting() {
    // Arrange
    let (debugging, program) = DebuggingShell::in_state("starting").expect("the session starts");
    let program = program.expect("a session that starts has a program");
    let is_handed_over = debugging.shell.wait_until_shown(|_| launch_of(&program).is_some());

    // Act
    let session = debugging.session();
    let start = debugging.newest_start();

    // Assert
    assert!(is_handed_over, "the program was not handed to the debugger: {program:?}");
    assert_eq!((session.get("state"), session.get("startNumber"), session.get("name")), (Some(&json!("starting")), Some(&json!(1)), Some(&json!("Zeta"))));
    assert_eq!(session.get("project"), Some(&path_text(&debugging.shell, "Zeta/Zeta.csproj")));
    assert_eq!((session.get("processId"), session.get("processName"), session.get("pauseReason"), session.get("pausedThread")), (None, None, None, None));
    assert_eq!((start.get("state"), start.get("withDebugger"), start.get("processId")), (Some(&json!("starting")), Some(&json!(true)), None));
    assert_eq!(debugging.is_starting(), Some(true));
}

/// Covers DEBUGRUN-076 and DEBUGRUN-077: when the program ends by itself, the session is stopped and tells that its start exited and with which exit code,
/// and the start has ended with that exit code and the process of the debugged program.
#[test]
fn session_when_the_program_ends_by_itself_should_tell_the_exit_code() {
    for exit_code in [0, 3] {
        // Arrange
        let debugging = DebuggingShell::new().expect("the shell can be set up");
        let program = debugging.start_running().expect("the program runs");

        // Act
        program.exit(exit_code);
        let has_ended = debugging.wait_for_session("stopped");

        // Assert
        assert!(has_ended, "exit code {exit_code}: the session goes on: {}", debugging.session());
        assert_eq!(debugging.session(), json!({ "state": "stopped", "lastEnd": { "startNumber": 1, "how": "exited", "exitCode": exit_code } }));
        assert!(debugging.wait_for_start("ended"), "exit code {exit_code}: the start goes on: {}", debugging.newest_start());
        let start = debugging.newest_start();
        assert_eq!((start.get("exitCode"), start.get("processId")), (Some(&json!(exit_code)), Some(&json!(DEBUGGED_PROCESS_ID))), "exit code {exit_code}");
        assert_eq!(debugging.is_starting(), Some(false));
    }
}

/// Covers DEBUGRUN-076, DEBUGRUN-077 and DEBUGRUN-026: when the debugger breaks down while the program runs, the session is stopped and tells that the
/// debugger failed, with the reason as a sentence and no exit code; the start has ended with the session, without an exit code.
#[test]
fn session_when_the_debugger_breaks_down_should_tell_that_the_debugger_failed() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let program = debugging.start_running().expect("the program runs");

    // Act
    program.crash();
    let has_ended = debugging.wait_for_session("stopped");

    // Assert
    assert!(has_ended, "the session goes on: {}", debugging.session());
    let session = debugging.session();
    let reason = session.pointer("/lastEnd/reason").and_then(Value::as_str).unwrap_or_default().to_owned();
    assert!(!reason.trim().is_empty(), "the end has no reason: {session}");
    assert_eq!(session, json!({ "state": "stopped", "lastEnd": { "startNumber": 1, "how": "debuggerFailed", "reason": reason } }));
    assert!(debugging.wait_for_start("ended"), "the start goes on: {}", debugging.newest_start());
    assert_eq!(debugging.newest_start().get("exitCode"), None, "the program did not end by itself");
}

/// Covers DEBUGRUN-077 and DEBUGRUN-076: when the debugger breaks down before the program runs, the start is not started and says why, and the session
/// that was starting has ended because the debugger failed.
#[test]
fn start_when_the_debugger_breaks_down_before_the_program_runs_should_be_not_started_with_the_reason() {
    // Arrange
    let (debugging, program) = DebuggingShell::in_state("starting").expect("the session starts");
    let program = program.expect("a session that starts has a program");

    // Act
    program.crash();
    let is_not_started = debugging.wait_for_start("notStarted");

    // Assert
    assert!(is_not_started, "the start goes on: {}", debugging.newest_start());
    let start = debugging.newest_start();
    assert!(!text_of(&start, "reason").trim().is_empty(), "the start has no reason: {start}");
    assert_eq!((start.get("processId"), start.get("exitCode"), debugging.is_starting()), (None, None, Some(false)));
    assert!(debugging.wait_for_session("stopped"), "the session goes on: {}", debugging.session());
    let session = debugging.session();
    assert_eq!((session.pointer("/lastEnd/how"), session.pointer("/lastEnd/startNumber")), (Some(&json!("debuggerFailed")), Some(&json!(1))));
    assert!(session.pointer("/lastEnd/reason").and_then(Value::as_str).is_some_and(|reason| !reason.trim().is_empty()), "the end has no reason: {session}");
}

/// Covers DEBUGRUN-077: when the debugger cannot be started, the start is not started and says why in the words of what failed, no state says that anything
/// runs, and a session can be started again.
#[test]
fn start_when_the_debugger_cannot_be_started_should_be_not_started_with_the_reason() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.fail_next_start();
    let debugging = DebuggingShell::with_debugger(fake_adapter).expect("the shell can be set up");

    // Act
    let outcome = debugging.shell.run(START);
    let mut build = debugging.started_build(&outcome).expect("the start builds first");
    build.send_response(BuildOutcome::Succeeded, [1, 0, 2, 0]).expect("the engine reads");
    let is_not_started = debugging.wait_for_start("notStarted");

    // Assert
    assert!(is_not_started, "the start goes on: {}", debugging.newest_start());
    let start = debugging.newest_start();
    let reason = text_of(&start, "reason");
    assert!(reason.contains("the fake debugger was told to fail this start"), "the reason does not say what failed: {reason}");
    assert_eq!((start.get("withDebugger"), start.get("processId"), debugging.is_starting()), (Some(&json!(true)), None, Some(false)));
    assert_eq!(debugging.session().get("state"), Some(&json!("stopped")));
    assert!(debugging.starter.asked().is_empty(), "the program was started without the debugger");
    assert!(debugging.shell.is_enabled(START), "a session can be started again");
}

/// Covers DEBUGRUN-076 and DEBUGRUN-077: the session tells the number of its start in `debug.starts`, which grows with each start.
#[test]
fn session_when_started_after_another_has_ended_should_tell_the_number_of_its_own_start() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let first = debugging.start_running().expect("the program runs");
    first.exit(0);
    assert!(debugging.wait_for_session("stopped"), "the first session goes on: {}", debugging.session());

    // Act
    let second = debugging.start_with(START);
    let is_running = debugging.wait_for_session("running");

    // Assert
    assert!(matches!(second, Ok((CommandOutcome::Started { operation: 2 }, _))), "the second start: {second:?}");
    assert!(is_running, "the second program does not run: {}", debugging.session());
    assert_eq!(debugging.session().get("startNumber"), Some(&json!(2)));
    let listed: Vec<(Value, Value, Value)> =
        debugging.starts().iter().map(|start| (start["number"].clone(), start["withDebugger"].clone(), start["state"].clone())).collect();
    assert_eq!(listed, [(json!(2), json!(true), json!("running")), (json!(1), json!(true), json!("ended"))]);
    assert_eq!(debugging.fake_adapter.start_count(), 2, "each session has a debugger of its own");
}

/// Covers DEBUGRUN-082 with DEBUGRUN-076 (decision, 2026-12-24): what the debugger says about a pause can be the message of an exception, which the program
/// wrote. An agent reads it only with the permission Read Program Output, and is told so without it; why the program paused it always reads.
#[test]
fn session_when_the_program_pauses_at_an_exception_should_withhold_its_words_from_an_agent() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let program = debugging.start_running().expect("the program runs");
    let words = "The token token7413 is not valid.";
    program.pause_saying("exception", words);
    let has_paused = debugging.wait_for_pause(1);
    let read_as_agent = |names_on: &[&'static str]| {
        let names_on: BTreeSet<&'static str> = names_on.iter().copied().collect();
        let read = |app: &mut App| StateRegistry::read(app, "debug.session").unwrap_or_default();
        debugging.shell.context.update(|app| CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names_on, read))
    };

    // Act
    let (withheld, allowed) = (read_as_agent(&[]), read_as_agent(&[READ_PROGRAM_OUTPUT.name]));

    // Assert
    assert!(has_paused, "the session does not pause: {}", debugging.session());
    assert!(!withheld.to_string().contains("token7413"), "{withheld}");
    assert!(text_of(&withheld, "withheld").contains(READ_PROGRAM_OUTPUT.name), "{withheld}");
    assert_eq!((withheld.get("pauseReason"), withheld.get("pauseText")), (Some(&json!("exception")), None), "{withheld}");
    assert_eq!((allowed.get("pauseText"), allowed.get("withheld")), (Some(&json!(words)), None), "{allowed}");
    assert_eq!(allowed, debugging.session(), "a person sees something else");
}

/// Covers DEBUGRUN-032: the debugger is told to stop steps only in the user's own code. That it does so is tested with the real debugger.
#[test]
fn start_when_the_program_is_handed_to_the_debugger_should_limit_steps_to_the_code_of_the_user() {
    // Arrange
    let debugging = DebuggingShell::new().expect("the shell can be set up");

    // Act
    let program = debugging.start_running().expect("the program runs");

    // Assert
    assert_eq!(launch_of(&program).map(|launch| launch.is_limited_to_user_code), Some(true));
}

/// Covers DEBUGRUN-004: when the program pauses while the user works in another program, Rustide comes to the front, as long as nobody has switched the option
/// for it off, which is on at first.
#[test]
fn session_when_the_program_pauses_behind_another_program_should_bring_the_main_window_to_the_front() {
    // Arrange
    let mut debugging = DebuggingShell::new().expect("the shell can be set up");
    let mut window = debugging.shell.open_window();
    let program = debugging.start_running().expect("the program runs");
    window.deactivate_window();
    let was_in_front = window.update(|shown, _| shown.is_window_active());

    // Act
    program.pause("breakpoint");
    let has_paused = debugging.wait_for_pause(1);
    debugging.shell.settle();

    // Assert
    assert!(has_paused && !was_in_front, "in front before: {was_in_front}, session: {}", debugging.session());
    assert!(window.update(|shown, _| shown.is_window_active()), "the program has paused and Rustide stays behind the other program");
}
