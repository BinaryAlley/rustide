//! Behavior tests for the console window of a debugged program (specs/debugger/running-and-stepping.md, DEBUGRUN-140 to DEBUGRUN-145): when one comes, what is
//! left of it, and that the program runs whatever fails. A stand-in takes the place of the window, its host and the startup hook, so nothing opens.

use rustide_debug_adapter::fixtures::FakeDebugAdapter;
use rustide_debug_console::{ConsoleEvent, HookStep, MessageToConsoleHost, fixtures::FakeConsoleWindow};
use serde_json::{Value, json};

use crate::{
    console_shell::{CONSOLE_STATE, ConsoleShell, PROGRAM},
    debugging_shell::{START, STEP_INTO, STOP_DEBUGGING, launch_of},
};

/// The words that every line about a missing window has (DEBUGRUN-145).
const ABOUT_THE_WINDOW: &str = "console window";

/// Returns the lines of the output that say something about the window.
fn lines_about_the_window(shell: &ConsoleShell) -> Vec<String> {
    shell.debugging.shell.lines().into_iter().filter(|line| line.contains(ABOUT_THE_WINDOW)).collect()
}

/// Waits until the output has a line about the window, and returns whether it names the project and `reason`.
fn is_told(shell: &ConsoleShell, reason: &str) -> bool {
    shell.debugging.shell.wait_until_shown(|_| !lines_about_the_window(shell).is_empty())
        && lines_about_the_window(shell).iter().any(|line| line.contains("Zeta") && line.contains(reason))
}

/// Waits until the session has ended, and returns what the window was told about it, if it was told once.
fn told_end(shell: &ConsoleShell, window: &FakeConsoleWindow) -> Option<MessageToConsoleHost> {
    shell.debugging.wait_for_session("stopped");
    shell.debugging.shell.settle();
    let mut ends = window.take_messages().into_iter().filter(|message| matches!(message, MessageToConsoleHost::Ended { .. }));
    let first = ends.next();
    if ends.next().is_none() { first } else { None }
}

/// Covers DEBUGRUN-140, DEBUGRUN-141 and DEBUGRUN-144: a start under the debugger opens one window, called after the program, before the debugger gets the
/// program, which has in its environment what its hook needs.
#[test]
fn start_when_the_program_is_a_console_program_should_open_a_window_and_tell_the_program_of_it() {
    for command in [START, STEP_INTO] {
        // Arrange
        let shell = ConsoleShell::new(FakeDebugAdapter::answering()).expect("the shell can be set up");

        // Act
        let (_, program) = shell.debugging.start_with(command).expect("the program starts");
        let window = shell.consoles.next_window();

        // Assert
        assert_eq!(shell.consoles.asked(), [PROGRAM], "{command}");
        let window = window.expect("the window was opened before the debugger was started");
        // The application asks the debugger to launch the program only while it is let run, so a wait on this thread alone would wait in vain.
        assert!(shell.debugging.shell.wait_until(|_| launch_of(&program).is_some()), "{command}: the debugger was not asked to launch the program");
        let environment = launch_of(&program).map_or_default(|launch| launch.environment);
        assert!(!window.environment().is_empty(), "{command}: the window has nothing for its program");
        assert!(window.environment().iter().all(|(name, value)| environment.get(name) == Some(value)), "{command}: the program got {environment:?}");
    }
}

/// Covers DEBUGRUN-140: a program with windows of its own gets no console window, and nothing is said about one.
#[test]
fn start_when_the_program_has_windows_of_its_own_should_open_no_console_window() {
    // Arrange
    let shell = ConsoleShell::with_windowed_program(FakeDebugAdapter::answering()).expect("the shell can be set up");

    // Act
    shell.debugging.start_running().expect("the program runs");

    // Assert
    assert_eq!(shell.consoles.asked(), Vec::<String>::new());
    assert_eq!(lines_about_the_window(&shell), Vec::<String>::new());
}

/// Covers DEBUGRUN-145 with DEBUGRUN-006: when the window cannot be opened the program runs as without one, what it writes is in the Output, and the Output and
/// the state say why.
#[test]
fn start_when_the_window_cannot_be_opened_should_run_the_program_without_it_and_say_why() {
    // Arrange
    let shell = ConsoleShell::new(FakeDebugAdapter::answering()).expect("the shell can be set up");
    shell.consoles.fail("the console host did not answer in time");

    // Act
    let program = shell.debugging.start_running().expect("the program runs");
    program.write("stdout", "Name?\n");
    let is_written = shell.debugging.shell.wait_until_shown(|waiting| waiting.lines().iter().any(|line| line.contains("Name?")));

    // Assert
    assert!(is_written, "the output does not have what the program wrote");
    assert!(is_told(&shell, "did not answer in time"), "the output: {:?}", shell.debugging.shell.lines());
    let state = shell.debugging.shell.state(CONSOLE_STATE);
    assert_eq!(state.get("isOpen"), Some(&json!(false)), "{state}");
    assert!(state.get("reason").and_then(Value::as_str).is_some_and(|reason| reason.contains("did not answer in time")), "{state}");
}

/// Covers DEBUGRUN-143 and DEBUGRUN-145: when the hook cannot move the program the window closes, and the program runs on without it.
#[test]
fn session_when_the_hook_cannot_move_the_program_should_let_the_window_go_and_run_on() {
    // Arrange
    let shell = ConsoleShell::new(FakeDebugAdapter::answering()).expect("the shell can be set up");
    let (window, _program) = shell.start_with_window().expect("the program runs with a window");

    // Act
    window.tell(ConsoleEvent::HookGreeted);
    window.tell(ConsoleEvent::ProgramNotMoved { step: HookStep::JoinConsole, system_error: Some(5) });
    let is_let_go = shell.debugging.shell.wait_until_shown(|_| window.is_let_go());

    // Assert
    assert!(is_let_go, "the window that nobody uses stays open");
    assert!(is_told(&shell, "5"), "the output: {:?}", shell.debugging.shell.lines());
    assert_eq!(shell.debugging.session().get("state"), Some(&json!("running")));
}

/// Covers DEBUGRUN-143 and DEBUGRUN-145: when the host goes, the program and its session go on, and the Output says that the window is not followed any more.
#[test]
fn session_when_the_console_host_breaks_down_should_go_on_and_say_so() {
    // Arrange
    let shell = ConsoleShell::new(FakeDebugAdapter::answering()).expect("the shell can be set up");
    let (window, program) = shell.start_with_window().expect("the program runs with a window");
    window.tell(ConsoleEvent::ProgramMoved);
    let was_open = shell.wait_for_open(true);

    // Act
    drop(window);
    let is_closed = shell.wait_for_open(false);

    // Assert
    assert!(was_open && is_closed, "the state does not follow the window: {}", shell.debugging.shell.state(CONSOLE_STATE));
    assert!(is_told(&shell, ""), "the output: {:?}", shell.debugging.shell.lines());
    assert_eq!(shell.debugging.session().get("state"), Some(&json!("running")));
    program.pause("breakpoint");
    assert!(shell.debugging.wait_for_pause(1), "the session does not go on: {}", shell.debugging.session());
}

/// Covers DEBUGRUN-142 and DEBUGRUN-143: however the session ends, the window is told once, with the exit code if one is known, and stays for the user.
#[test]
fn session_when_it_ends_should_tell_the_window_how_and_leave_it_open() {
    for (case, exit_code) in [("the program ends", Some(3)), ("Stop Debugging", None), ("the debugger breaks down", None)] {
        // Arrange
        let shell = ConsoleShell::new(FakeDebugAdapter::answering()).expect("the shell can be set up");
        let (window, program) = shell.start_with_window().expect("the program runs with a window");
        window.tell(ConsoleEvent::ProgramMoved);

        // Act
        match (case, exit_code) {
            (_, Some(code)) => program.exit(code),
            ("Stop Debugging", None) => assert_eq!(shell.debugging.shell.run(STOP_DEBUGGING), rustide_commands::CommandOutcome::Completed),
            (_, None) => program.crash(),
        }
        let told = told_end(&shell, &window);

        // Assert
        assert_eq!(told, Some(MessageToConsoleHost::Ended { exit_code, closes: false }), "{case}");
        assert!(!window.is_let_go(), "{case}: the window closes without Enter");
        let state = shell.debugging.shell.state(CONSOLE_STATE);
        assert_eq!((state.get("isOpen"), state.get("hasProgramEnded")), (Some(&json!(true)), Some(&json!(true))), "{case}: {state}");
    }
}

/// Covers DEBUGRUN-143 and DEBUGRUN-145 with DEBUGRUN-085: Stop Debugging while the window is still being opened gives the start up. No debugger starts, and
/// the window that comes all the same is let go at once, so that none is left without a program.
#[test]
fn stop_debugging_when_the_window_is_being_opened_should_let_go_of_the_window_that_comes_later() {
    // Arrange
    let shell = ConsoleShell::new(FakeDebugAdapter::answering()).expect("the shell can be set up");
    let holding = shell.consoles.hold();
    let outcome = shell.debugging.shell.run(START);
    let mut build = shell.debugging.started_build(&outcome).expect("the build starts");
    build.send_response(rustide_host_protocol::BuildOutcome::Succeeded, [1, 0, 2, 0]).expect("the build is followed");
    let is_opening = shell.debugging.shell.wait_until_shown(|_| !shell.consoles.asked().is_empty());

    // Act
    let stopping = shell.debugging.shell.run(STOP_DEBUGGING);
    drop(holding);
    shell.debugging.shell.settle();
    let window = shell.consoles.next_window();

    // Assert
    assert!(is_opening, "no window is being opened");
    assert_eq!(stopping, rustide_commands::CommandOutcome::Completed);
    assert!(window.is_none_or(|late| late.is_let_go()), "a window is left without a program");
    assert_eq!(shell.debugging.fake_adapter.start_count(), 0, "a debugger was started");
    assert_eq!(shell.debugging.newest_start().get("state"), Some(&json!("notStarted")));
}

/// Covers DEBUGRUN-143: a window lives no longer than its Rustide, also when it only waits for Enter.
#[test]
fn exit_rustide_when_a_window_waits_for_enter_should_let_it_go() {
    // Arrange
    let shell = ConsoleShell::new(FakeDebugAdapter::answering()).expect("the shell can be set up");
    let (window, program) = shell.start_with_window().expect("the program runs with a window");
    program.exit(0);
    let end = told_end(&shell, &window);
    let was_open = !window.is_let_go();

    // Act
    shell.debugging.shell.context.update(rustide_user_interface::exit_rustide);
    let is_let_go = shell.debugging.shell.wait_until_shown(|_| window.is_let_go());

    // Assert
    assert!(end.is_some() && was_open, "the window did not wait: {end:?}");
    assert!(is_let_go, "the window is left without a Rustide");
}
