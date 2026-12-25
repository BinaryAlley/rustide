//! Behavior tests of the startup hook with a real .NET program and the real console host (DEBUGRUN-141, DEBUGRUN-143 to DEBUGRUN-145). The program starts as
//! under the debugger, with pipes as its streams. No window opens.

use std::io::Read as _;

use rustide_debug_console::{ConsoleEvent, HookStep};

use crate::debugged_console::{BuiltProgram, HostedConsole, RunningProgram, built_hook};

/// Opens a console and starts the program in it so that it does what `argument` says.
///
/// # Errors
///
/// Returns what went wrong.
fn start(program: &BuiltProgram, argument: &str) -> Result<(HostedConsole, RunningProgram), String> {
    let hook = built_hook()?;
    let user_hooks = hook.to_string_lossy().into_owned();
    let hosted = HostedConsole::open("Asking.exe", &hook, Some(&user_hooks))?;
    let running = program.start(argument, &hosted.window).map_err(|error| error.to_string())?;
    Ok((hosted, running))
}

/// Returns what `running` has written to the pipes that it was started with, once it has ended.
fn piped(running: &mut RunningProgram) -> String {
    let mut text = String::new();
    let (output, error) = (running.process.stdout.take(), running.process.stderr.take());
    let read = output.map(|mut pipe| pipe.read_to_string(&mut text)).into_iter().chain(error.map(|mut pipe| pipe.read_to_string(&mut text)));
    // The iterator reads one after the other, which is enough for a few lines.
    assert!(read.into_iter().all(|result| result.is_ok()), "the pipes cannot be read");
    text
}

/// Covers DEBUGRUN-141 and DEBUGRUN-144: the program reads what is typed, also before it asks, and what it writes shows in the window and nowhere else. The
/// variables of the hook are gone, and the hooks of the user are still there.
#[test]
fn hook_when_the_program_starts_should_move_its_three_streams_into_the_window() {
    // Arrange
    let program = BuiltProgram::new().expect("the program is built");
    let (mut hosted, mut running) = start(&program, "ask").expect("the program starts");

    // Act
    hosted.console.type_keys("Ada\r").expect("the console takes keys");
    let is_moved = hosted.wait_for(|event| *event == ConsoleEvent::ProgramMoved);
    let is_shown = hosted.wait_for_text("Hello Ada");
    let status = running.wait();

    // Assert
    assert!(is_moved && is_shown, "{:?}", hosted.told);
    assert!(hosted.shows("left 0, hooks kept"), "{:?}", hosted.told);
    assert_eq!(status.and_then(|ended| ended.code()), Some(3));
    assert_eq!(piped(&mut running), "", "the program wrote to its old streams");
}

/// Covers DEBUGRUN-141: Ctrl+C goes to the program and does not end the host.
#[test]
fn hook_when_control_c_is_pressed_should_let_the_program_have_it() {
    // Arrange
    let program = BuiltProgram::new().expect("the program is built");
    let (mut hosted, mut running) = start(&program, "wait").expect("the program starts");
    let is_ready = hosted.wait_for_text("ready");

    // Act
    hosted.console.type_keys("\u{3}").expect("the console takes keys");
    let status = running.wait();
    let is_shown = hosted.wait_for_text("Ctrl+C came");

    // Assert
    assert!(is_ready && is_shown, "{:?}", hosted.told);
    assert_eq!(status.and_then(|ended| ended.code()), Some(5));
    assert!(!hosted.window.events.is_closed(), "the host has ended");
}

/// Covers DEBUGRUN-141: closing the window ends the program, and the host with it.
#[test]
fn hook_when_the_window_is_closed_by_hand_should_let_the_program_end() {
    // Arrange
    let program = BuiltProgram::new().expect("the program is built");
    let (mut hosted, mut running) = start(&program, "wait").expect("the program starts");
    let is_ready = hosted.wait_for_text("ready");

    // Act
    hosted.console.close();
    let status = running.wait();

    // Assert
    assert!(is_ready, "{:?}", hosted.told);
    assert!(status.is_some_and(|ended| !ended.success()), "{status:?}");
    assert!(hosted.wait_for_close().is_some(), "the host is still there");
}

/// Covers DEBUGRUN-143: when the host breaks down, the program goes on in the window, and reads and writes there.
#[test]
fn hook_when_the_host_breaks_down_should_let_the_program_go_on() {
    // Arrange
    let program = BuiltProgram::new().expect("the program is built");
    let (mut hosted, mut running) = start(&program, "ask").expect("the program starts");
    let is_asked = hosted.wait_for_text("Name?");

    // Act
    hosted.console.end_program().expect("the host can be ended");
    let is_noticed = !hosted.wait_for(|_| false) && hosted.window.events.is_closed();
    hosted.console.type_keys("Ada\r").expect("the console takes keys");
    let status = running.wait();

    // Assert
    assert!(is_asked && is_noticed, "{:?}", hosted.told);
    assert_eq!(status.and_then(|ended| ended.code()), Some(3));
}

/// Covers DEBUGRUN-145: when the program cannot join the console, or nobody listens, it runs as without a window, with the streams that it had.
#[test]
fn hook_when_something_fails_should_leave_the_program_its_streams() {
    let program = BuiltProgram::new().expect("the program is built");
    for (case, variable, value, is_told) in
        [("no such process", "RUSTIDE_CONSOLE_PROCESS", "4000000001", true), ("nobody listens", "RUSTIDE_CONSOLE_PIPE", r"\\.\pipe\rustide-test-nobody", false)]
    {
        // Arrange
        let hook = built_hook().expect("the hook was built");
        let mut hosted = HostedConsole::open("Asking.exe", &hook, None).expect("the host greets");
        hosted.window.environment.insert(variable.to_owned(), value.to_owned());

        // Act
        let mut running = program.start("ask", &hosted.window).expect("the program starts");
        drop(running.process.stdin.take());
        let status = running.wait();
        let has_failed =
            is_told && hosted.wait_for(|event| matches!(event, ConsoleEvent::ProgramNotMoved { step: HookStep::JoinConsole, system_error: Some(_) }));

        // Assert
        let written = piped(&mut running);
        assert_eq!(status.and_then(|ended| ended.code()), Some(3), "case: {case}: {written}");
        assert!(written.contains("Hello nobody") && written.contains("left 0, hooks none"), "case: {case}: {written}");
        assert_eq!(has_failed, is_told, "case: {case}: {:?}", hosted.told);
    }
}
