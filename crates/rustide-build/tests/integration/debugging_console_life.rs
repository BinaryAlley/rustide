//! Behavior tests for how long the console window of a debugged program lives (specs/debugger/running-and-stepping.md, DEBUGRUN-141 to DEBUGRUN-145): Restart,
//! the next start, a silent startup hook, and the option that closes the window (specs/options/pages/debugging.md, OPTDEBUG-033).

use std::{
    thread,
    time::{Duration, Instant},
};

use rustide_debug_adapter::fixtures::FakeDebugAdapter;
use rustide_debug_console::{ConsoleEvent, HookStep, MessageToConsoleHost, fixtures::FakeConsoleWindow};
use rustide_host_protocol::BuildOutcome;
use rustide_user_interface::{Setting, SettingsRegistry};
use serde_json::{Value, json};

use crate::{
    console_shell::{CONSOLE_STATE, ConsoleShell, PROGRAM},
    debugging_shell::{START, STEP_INTO, STEP_OVER, STOP_DEBUGGING, launch_of},
};

/// Ends the session and starts its project again.
const RESTART: &str = "debug.restart";

/// The option, as the test changes it.
const CLOSE_CONSOLE: Setting<bool> = Setting { name: "debug.close-console-when-stopped", default: false, description: "The test's own view of it." };

/// An option that gives the program a variable, as the test changes it.
const SUPPRESS_OPTIMIZATION: Setting<bool> = Setting { name: "debug.suppress-optimization", default: false, description: "The test's own view of it." };

/// A time on the application's clock that is over shortly before a program has outlived its console host for 2 seconds.
const JUST_BEFORE_THE_LIMIT: Duration = Duration::from_millis(1_900);

/// What brings [`JUST_BEFORE_THE_LIMIT`] shortly past the 2 seconds.
const PAST_THE_LIMIT: Duration = Duration::from_millis(200);

/// How long a test waits for another thread. It only guards against a test hanging.
const PATIENCE: Duration = Duration::from_secs(60);

/// Lets the application work until `is_met` holds, without any time passing on its clock, and returns whether that happened.
fn wait_with_the_clock_still(shell: &ConsoleShell, is_met: impl Fn() -> bool) -> bool {
    let deadline = Instant::now() + PATIENCE;
    while Instant::now() < deadline {
        shell.debugging.shell.context.run_until_parked();
        if is_met() {
            return true;
        }
        thread::park_timeout(Duration::from_millis(5));
    }
    false
}

/// Returns the lines of the output about a console window.
fn lines_about_the_window(shell: &ConsoleShell) -> Vec<String> {
    shell.debugging.shell.lines().into_iter().filter(|line| line.contains("console window")).collect()
}

/// Returns the ends that `window` was told.
fn told_ends(window: &FakeConsoleWindow) -> Vec<MessageToConsoleHost> {
    window.take_messages().into_iter().filter(|message| matches!(message, MessageToConsoleHost::Ended { .. })).collect()
}

/// Covers DEBUGRUN-140 and DEBUGRUN-144: every command that starts the debugger opens one window first, and the program gets what its hook needs beside its own
/// variables.
#[test]
fn start_when_the_window_is_open_should_start_the_debugger_and_hand_the_program_its_variables() {
    for command in [START, STEP_INTO, STEP_OVER] {
        // Arrange
        let shell = ConsoleShell::new(FakeDebugAdapter::answering()).expect("the shell can be set up");
        shell.debugging.shell.context.update(|app| SettingsRegistry::set(app, &SUPPRESS_OPTIMIZATION, true));
        let holding = shell.consoles.hold();

        // Act
        let outcome = shell.debugging.shell.run(command);
        let mut build = shell.debugging.started_build(&outcome).expect("the build starts");
        build.send_response(BuildOutcome::Succeeded, [1, 0, 2, 0]).expect("the build is followed");
        let is_opening = shell.debugging.shell.wait_until_shown(|_| !shell.consoles.asked().is_empty());
        shell.debugging.shell.settle();
        let started_before = shell.debugging.fake_adapter.start_count();
        drop(holding);
        let has_process = shell.debugging.shell.wait_until(|waiting| waiting.state("debug.session").get("processId").is_some());

        // Assert
        assert!(is_opening && has_process, "{command}: {}", shell.debugging.session());
        assert_eq!((started_before, shell.consoles.asked()), (0, vec![PROGRAM.to_owned()]), "{command}");
        let window = shell.consoles.next_window().expect("the window was opened");
        let launch = shell.debugging.fake_adapter.next_program().and_then(|program| launch_of(&program)).expect("the debugger was handed the program");
        let mut expected = window.environment().clone();
        expected.insert("DOTNET_JITMinOpts".to_owned(), "1".to_owned());
        assert_eq!(launch.environment, expected, "{command}");
    }
}

/// Covers DEBUGRUN-143: Restart closes the window of the program that it ends, also one that waits for a key by then, and the new start opens one of its own.
/// Nothing is said about a failure.
#[test]
fn restart_when_the_program_has_a_window_should_close_it_and_open_another_one() {
    // Arrange
    let shell = ConsoleShell::new(FakeDebugAdapter::answering()).expect("the shell can be set up");
    let (first, _program) = shell.start_with_window().expect("the program runs with a window");
    first.tell(ConsoleEvent::ProgramMoved);

    // Act
    let outcome = shell.debugging.shell.run(RESTART);
    let _next_program = shell.debugging.finish_start(&outcome).expect("the start goes on");
    let is_running = shell.debugging.wait_for_session("running");
    let second = shell.consoles.next_window();
    shell.debugging.shell.settle();

    // Assert
    assert!(is_running && first.is_let_go(), "the old window stays open");
    assert!(second.is_some_and(|window| !window.is_let_go()), "the new start has no window");
    let state = shell.debugging.shell.state(CONSOLE_STATE);
    assert_eq!((state.get("isOpen"), state.get("startNumber")), (Some(&json!(true)), Some(&json!(2))), "{state}");
    assert_eq!(lines_about_the_window(&shell), Vec::<String>::new());
}

/// Covers DEBUGRUN-143 and DEBUGRUN-149: a window that waits for a key does not hinder the next start and closes when that opens its window, not before. When
/// that window cannot be opened, the old one stays. The state tells of the last start.
#[test]
fn start_when_a_window_waits_for_a_key_should_close_it_as_the_new_one_opens() {
    for can_open in [true, false] {
        // Arrange
        let shell = ConsoleShell::new(FakeDebugAdapter::answering()).expect("the shell can be set up");
        let (first, program) = shell.start_with_window().expect("the program runs with a window");
        first.tell(ConsoleEvent::ProgramMoved);
        program.exit(0);
        let has_ended = shell.debugging.wait_for_session("stopped");
        let holding = shell.consoles.hold();
        if !can_open {
            shell.consoles.fail("the test wants no window");
        }

        // Act
        let outcome = shell.debugging.shell.run(START);
        let mut build = shell.debugging.started_build(&outcome).expect("the build starts");
        build.send_response(BuildOutcome::Succeeded, [1, 0, 2, 0]).expect("the build is followed");
        let is_opening = shell.debugging.shell.wait_until_shown(|_| shell.consoles.asked().len() == 2);
        shell.debugging.shell.settle();
        let was_waiting = !first.is_let_go();
        drop(holding);
        let is_running = shell.debugging.wait_for_session("running");
        shell.debugging.shell.settle();

        // Assert
        assert!(has_ended && is_opening && was_waiting && is_running, "can open: {can_open}");
        assert_eq!(first.is_let_go(), can_open, "can open: {can_open}");
        assert_eq!(shell.consoles.next_window().is_some_and(|second| !second.is_let_go()), can_open, "can open: {can_open}");
        assert_eq!(shell.debugging.shell.state(CONSOLE_STATE).get("isOpen"), Some(&json!(can_open)), "can open: {can_open}");
        assert_eq!(lines_about_the_window(&shell).len(), usize::from(!can_open), "closing the old window is no failure");
    }
}

/// Covers DEBUGRUN-142: the window is told the process of its program once, before the end.
#[test]
fn session_when_the_program_runs_should_tell_the_window_its_process_once() {
    // Arrange
    let shell = ConsoleShell::new(FakeDebugAdapter::answering()).expect("the shell can be set up");
    let (window, program) = shell.start_with_window().expect("the program runs with a window");
    window.tell(ConsoleEvent::ProgramMoved);
    let process_id = shell.debugging.session().get("processId").and_then(Value::as_u64).and_then(|number| u32::try_from(number).ok());

    // Act
    program.pause("breakpoint");
    let has_paused = shell.debugging.wait_for_pause(1);
    program.exit(4);
    let has_ended = shell.debugging.wait_for_session("stopped");
    shell.debugging.shell.settle();

    // Assert
    let process_id = process_id.expect("the debugger has told the process");
    assert!(has_paused && has_ended);
    assert_eq!(window.take_messages(), [MessageToConsoleHost::Running { process_id }, MessageToConsoleHost::Ended { exit_code: Some(4), closes: false }]);
}

/// Covers DEBUGRUN-149: when the user has closed the window with a key, the state says that no window is open, and gives no reason.
#[test]
fn console_when_the_user_has_closed_the_window_should_not_be_open() {
    // Arrange
    let shell = ConsoleShell::new(FakeDebugAdapter::answering()).expect("the shell can be set up");
    let before = shell.debugging.shell.state(CONSOLE_STATE);
    let (window, program) = shell.start_with_window().expect("the program runs with a window");
    window.tell(ConsoleEvent::ProgramMoved);
    program.exit(0);
    let has_ended = shell.debugging.wait_for_session("stopped");

    // Act
    drop(window);
    let is_closed = shell.wait_for_open(false);
    shell.debugging.shell.settle();

    // Assert
    assert!(has_ended && is_closed);
    assert_eq!([before, shell.debugging.shell.state(CONSOLE_STATE)], [json!({"isOpen": false}), json!({"isOpen": false})]);
}

/// Covers OPTDEBUG-033 and DEBUGRUN-142: the option closes the window at once when it is on as the session ends, whatever it was before, and is off at first.
#[test]
fn session_when_it_ends_should_close_the_window_as_the_option_says_then() {
    for (case, at_start, at_end, closes) in [
        ("not chosen", None, None, false),
        ("on", Some(true), None, true),
        ("switched on later", None, Some(true), true),
        ("switched off later", Some(true), Some(false), false),
    ] {
        // Arrange
        let shell = ConsoleShell::new(FakeDebugAdapter::answering()).expect("the shell can be set up");
        let choose = |value: Option<bool>| {
            if let Some(is_on) = value {
                shell.debugging.shell.context.update(|app| SettingsRegistry::set(app, &CLOSE_CONSOLE, is_on));
            }
        };
        choose(at_start);
        let (window, _program) = shell.start_with_window().expect("the program runs with a window");
        window.tell(ConsoleEvent::ProgramMoved);
        choose(at_end);

        // Act
        shell.debugging.shell.run(STOP_DEBUGGING);
        let has_ended = shell.debugging.wait_for_session("stopped");
        shell.debugging.shell.settle();

        // Assert
        assert!(has_ended, "case: {case}");
        assert_eq!(told_ends(&window), [MessageToConsoleHost::Ended { exit_code: None, closes }], "case: {case}");
        assert_eq!(window.is_let_go(), closes, "case: {case}");
        assert_eq!(shell.debugging.shell.state(CONSOLE_STATE).get("isOpen"), Some(&json!(!closes)), "case: {case}");
    }
}

/// Covers DEBUGRUN-145: a startup hook that says nothing 10 seconds after the program runs, such as in a program without startup hooks, counts as failed. One
/// that has moved the program does not, however long that runs.
#[test]
fn session_when_the_hook_stays_silent_should_let_the_window_go_after_a_while() {
    for has_moved in [false, true] {
        // Arrange
        let shell = ConsoleShell::new(FakeDebugAdapter::answering()).expect("the shell can be set up");
        let (window, _program) = shell.start_with_window().expect("the program runs with a window");
        if has_moved {
            window.tell(ConsoleEvent::ProgramMoved);
        }

        // Act
        for _ in 0..4 {
            shell.debugging.shell.settle();
        }

        // Assert
        assert_eq!(window.is_let_go(), !has_moved, "moved: {has_moved}");
        assert_eq!(shell.debugging.session().get("state"), Some(&json!("running")), "moved: {has_moved}");
        let lines = lines_about_the_window(&shell);
        assert_eq!(lines.len(), usize::from(!has_moved), "moved: {has_moved}: {lines:?}");
        assert!(lines.iter().all(|line| line.contains("Zeta") && line.contains("in time")), "{lines:?}");
    }
}

/// Covers DEBUGRUN-145: each step at which the hook can fail is said in other words, one line each, with what the operating system said, and the state has the
/// same words.
#[test]
fn session_when_the_hook_cannot_move_the_program_should_say_where_it_failed() {
    let mut told = Vec::new();
    for (step, system_error) in [(HookStep::LeaveConsole, Some(5)), (HookStep::JoinConsole, Some(5)), (HookStep::OpenStreams, Some(5)), (HookStep::Other, None)]
    {
        // Arrange
        let shell = ConsoleShell::new(FakeDebugAdapter::answering()).expect("the shell can be set up");
        let (window, _program) = shell.start_with_window().expect("the program runs with a window");

        // Act
        window.tell(ConsoleEvent::ProgramNotMoved { step, system_error });
        let is_told = shell.debugging.shell.wait_until_shown(|_| !lines_about_the_window(&shell).is_empty());
        shell.debugging.shell.settle();

        // Assert
        let lines = lines_about_the_window(&shell);
        assert!(is_told && lines.len() == 1, "{step:?}: {lines:?}");
        assert_eq!(lines.first().is_some_and(|line| line.contains("(os error 5)")), system_error.is_some(), "{step:?}: {lines:?}");
        let state = shell.debugging.shell.state(CONSOLE_STATE);
        let reason = state.get("reason").and_then(Value::as_str).unwrap_or_default();
        assert!(lines.iter().all(|line| line.contains(reason)) && !reason.is_empty(), "{step:?}: {state}");
        told.extend(lines);
    }
    told.sort();
    told.dedup();
    assert_eq!(told.len(), 4, "two steps are told alike: {told:?}");
}

/// Covers DEBUGRUN-141 and DEBUGRUN-143: when the user closes the window by hand, the host goes first and the program a moment later. Nothing has failed then.
#[test]
fn session_when_the_window_is_closed_by_hand_should_end_without_a_warning() {
    // Arrange
    let shell = ConsoleShell::new(FakeDebugAdapter::answering()).expect("the shell can be set up");
    let (window, program) = shell.start_with_window().expect("the program runs with a window");
    window.tell(ConsoleEvent::ProgramMoved);

    // Act
    drop(window);
    let is_closed = shell.wait_for_open(false);
    program.exit(-1_073_741_510);
    let has_ended = shell.debugging.wait_for_session("stopped");
    shell.debugging.shell.settle();

    // Assert
    assert!(is_closed && has_ended);
    assert_eq!(lines_about_the_window(&shell), Vec::<String>::new());
}

/// Covers DEBUGRUN-145: when the host has gone, nothing is said before 2 seconds are over. Then one line says that the window is not followed any more, if the
/// program still runs, also while it is paused. A program that had not moved into the window yet runs without one.
#[test]
fn session_when_the_program_outlives_its_console_host_should_say_so_once_after_2_seconds() {
    for (has_moved, is_paused, expected) in [
        (true, false, "Rustide cannot follow the console window of Zeta any more"),
        (true, true, "Rustide cannot follow the console window of Zeta any more"),
        (false, false, "Zeta runs without a console window"),
    ] {
        // Arrange
        let case = format!("moved: {has_moved}, paused: {is_paused}");
        let shell = ConsoleShell::new(FakeDebugAdapter::answering()).expect("the shell can be set up");
        let (window, program) = shell.start_with_window().expect("the program runs with a window");
        if has_moved {
            window.tell(ConsoleEvent::ProgramMoved);
        }
        if is_paused {
            program.pause("breakpoint");
            assert!(shell.debugging.wait_for_pause(1), "{case}: {}", shell.debugging.session());
        }

        // Act
        drop(window);
        let is_closed = wait_with_the_clock_still(&shell, || shell.debugging.shell.state(CONSOLE_STATE).get("isOpen") == Some(&json!(false)));
        shell.debugging.shell.context.executor().advance_clock(JUST_BEFORE_THE_LIMIT);
        shell.debugging.shell.context.run_until_parked();
        let state_before = shell.debugging.shell.state(CONSOLE_STATE);
        let lines_before = lines_about_the_window(&shell);
        shell.debugging.shell.context.executor().advance_clock(PAST_THE_LIMIT);
        let is_said = wait_with_the_clock_still(&shell, || !lines_about_the_window(&shell).is_empty());
        shell.debugging.shell.settle();

        // Assert
        assert!(is_closed, "{case}: {state_before}");
        assert_eq!((state_before, lines_before), (json!({"isOpen": false}), Vec::new()), "{case}: said too early");
        let lines = lines_about_the_window(&shell);
        assert!(is_said && lines.len() == 1 && lines.iter().all(|line| line.contains(expected)), "{case}: {lines:?}");
        let state = shell.debugging.shell.state(CONSOLE_STATE);
        let reason = state.get("reason").and_then(Value::as_str).unwrap_or_default();
        assert!(reason.contains(expected), "{case}: {state}");
        assert_eq!(shell.debugging.session().get("state"), Some(&json!(if is_paused { "paused" } else { "running" })), "{case}");
    }
}

/// Covers DEBUGRUN-145: a program that ends within the 2 seconds after its host was closed with it, so nothing is said, neither then nor later.
#[test]
fn session_when_the_program_ends_within_2_seconds_after_its_console_host_should_say_nothing() {
    // Arrange
    let shell = ConsoleShell::new(FakeDebugAdapter::answering()).expect("the shell can be set up");
    let (window, program) = shell.start_with_window().expect("the program runs with a window");
    window.tell(ConsoleEvent::ProgramMoved);

    // Act
    drop(window);
    let is_closed = wait_with_the_clock_still(&shell, || shell.debugging.shell.state(CONSOLE_STATE).get("isOpen") == Some(&json!(false)));
    shell.debugging.shell.context.executor().advance_clock(JUST_BEFORE_THE_LIMIT);
    program.exit(-1_073_741_510);
    let has_ended = wait_with_the_clock_still(&shell, || shell.debugging.session().get("state") == Some(&json!("stopped")));
    shell.debugging.shell.settle();

    // Assert
    assert!(is_closed && has_ended, "{}", shell.debugging.session());
    assert_eq!(lines_about_the_window(&shell), Vec::<String>::new());
    assert_eq!(shell.debugging.shell.state(CONSOLE_STATE), json!({"isOpen": false}));
}

/// Covers DEBUGRUN-143: a window whose debugger does not start is let go, because no program will come.
#[test]
fn start_when_the_debugger_does_not_start_should_let_the_window_go() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.fail_next_start();
    let shell = ConsoleShell::new(fake_adapter).expect("the shell can be set up");

    // Act
    let outcome = shell.debugging.shell.run(START);
    let mut build = shell.debugging.started_build(&outcome).expect("the build starts");
    build.send_response(BuildOutcome::Succeeded, [1, 0, 2, 0]).expect("the build is followed");
    let is_given_up = shell.debugging.wait_for_start("notStarted");
    shell.debugging.shell.settle();

    // Assert
    let window = shell.consoles.next_window().expect("the window was opened first");
    assert!(is_given_up && window.is_let_go(), "the window stays without a program");
    assert_eq!(shell.debugging.shell.state(CONSOLE_STATE), json!({"isOpen": false}));
}
