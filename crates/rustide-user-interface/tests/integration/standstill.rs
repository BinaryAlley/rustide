//! Integration tests for how the debug service tells that the debugged program stands still because of the debugger (specs/debugger/running-and-stepping.md,
//! DEBUGRUN-130). The debugger that answers by itself lists the calls also of a program that runs, as the real one does when it has stopped the program once
//! too often.

use std::{process, sync::Arc, time::Duration};

use rustide_debug_adapter::{AdapterRequest, fixtures::FakeDebuggedProgram};
use rustide_user_interface::DebugService;
use rustide_workspace::STANDSTILL_LOOK_INTERVAL;
use serde_json::{Value, json};

use crate::{debug_service::DebuggedShell, file_command_shell::UNTOUCHED};

/// What the status bar and the output say of a program that stands still.
const STANDS_STILL: &str = "stands still";

/// What they say when it does so no longer.
const RUNS_AFTER_ALL: &str = "does not stand still any more";

/// Returns a clock which says that every program has used `processor_time`.
fn clock_at(processor_time: Option<Duration>) -> impl Fn(u32) -> Option<Duration> + Send + Sync + 'static {
    move |_| processor_time
}

/// Begins a session whose program was paused by Break All, let run on and has used `processor_time`, and lets the status bar say nothing of it.
///
/// # Errors
///
/// Returns what did not happen.
fn let_run_after_break_all(processor_time: Option<Duration>) -> Result<(DebuggedShell, FakeDebuggedProgram), String> {
    let debugged = DebuggedShell::new()?;
    debugged.command(|service, _| service.set_processor_clock(Arc::new(clock_at(processor_time))));
    let program = debugged.begin_running(1)?;
    break_all_and_continue(&debugged)?;
    debugged.shell.set_status(UNTOUCHED);
    Ok((debugged, program))
}

/// Pauses the program with Break All and lets it run on.
///
/// # Errors
///
/// Returns what did not happen.
fn break_all_and_continue(debugged: &DebuggedShell) -> Result<(), String> {
    debugged.command(DebugService::pause).map_err(|error| error.to_string())?;
    let is_paused = debugged.wait_for_state("paused");
    debugged.command(DebugService::resume).map_err(|error| error.to_string())?;
    if is_paused && debugged.wait_for_state("running") { Ok(()) } else { Err(format!("the program did not pause and run on: {}", debugged.session())) }
}

/// Lets the time of the application pass until `is_met` holds, and returns whether that happened.
fn pass_until(debugged: &DebuggedShell, is_met: impl Fn(&DebuggedShell) -> bool) -> bool {
    debugged.wait_until(|waiting| {
        waiting.shell.context.executor().advance_clock(STANDSTILL_LOOK_INTERVAL);
        is_met(waiting)
    })
}

/// Lets the time of the application pass for much longer than it takes to find a standstill, giving the debugger the time to answer.
fn pass_long(debugged: &DebuggedShell, program: &FakeDebuggedProgram) {
    for identifier in 100..150 {
        debugged.shell.context.executor().advance_clock(STANDSTILL_LOOK_INTERVAL);
        debugged.shell.context.run_until_parked();
        // The debugger has answered everything that came before once this is there.
        program.report("breakpoint", json!({"reason": "changed", "breakpoint": {"id": identifier, "line": 3, "verified": true}}));
        debugged.shell.context.run_until_parked();
    }
}

/// Returns whether the state says that the program stands still.
fn is_standing_still(debugged: &DebuggedShell) -> bool {
    debugged.session().get("isStandingStill") == Some(&json!(true))
}

/// Returns how often the debugger was asked for one call, as only a look does.
fn asked_count(program: &FakeDebuggedProgram) -> usize {
    program.requests().iter().filter(|request| matches!(request, AdapterRequest::StackTrace { frame_limit: 1, .. })).count()
}

/// Covers DEBUGRUN-130 and DEBUGRUN-076: a program that stands still is told in the status bar and as a warning in the output, with the project and both ways
/// out, and in the state, which goes on to say that the program runs. Nothing is ended. Stop Debugging ends it as always.
#[test]
fn debug_service_when_the_program_stands_still_should_say_so_and_what_helps() {
    // Arrange
    let (debugged, program) = let_run_after_break_all(Some(Duration::ZERO)).expect("the program runs on");
    let before = debugged.session();

    // Act
    let is_told = pass_until(&debugged, is_standing_still);
    let (session, status) = (debugged.session(), debugged.shell.status());
    let kind = debugged.wait_for_line(STANDS_STILL);
    let stopping = debugged.command(DebugService::stop);

    // Assert
    assert_eq!((is_told, before.get("isStandingStill"), &session["state"]), (true, None, &json!("running")), "session: {session}");
    for word in ["Shop", STANDS_STILL, "Restart", "Stop Debugging"] {
        assert!(status.contains(word), "{word} is missing: {status}");
    }
    assert_eq!(kind.as_deref(), Some("warning"));
    assert!(asked_count(&program) >= 20, "asked {} times", asked_count(&program));
    assert_eq!(stopping, Ok(()));
    let stopped = debugged.session();
    assert_eq!((&stopped["state"], stopped.pointer("/lastEnd/how"), stopped.get("isStandingStill")), (&json!("stopped"), Some(&json!("stopped")), None));
}

/// Covers DEBUGRUN-130: when the program does something after all, the status bar and the output say so, and the state says nothing more of it.
#[test]
fn debug_service_when_a_program_that_stood_still_does_something_should_take_it_back() {
    // Arrange
    let (debugged, program) = let_run_after_break_all(Some(Duration::ZERO)).expect("the program runs on");
    let was_told = pass_until(&debugged, is_standing_still);

    // Act
    program.write("stdout", "still here\n");
    let kind = debugged.wait_for_line(RUNS_AFTER_ALL);

    // Assert
    assert_eq!((was_told, kind.as_deref()), (true, Some("buildMessage")));
    assert_eq!((debugged.session().get("isStandingStill"), &debugged.session()["state"]), (None, &json!("running")));
    assert!(debugged.shell.status().contains(RUNS_AFTER_ALL), "status: {}", debugged.shell.status());
}

/// Covers DEBUGRUN-130 and DEBUGRUN-024: Break All works while the program stands still. The pause is told as always, and after the next Continue Rustide looks
/// again.
#[test]
fn debug_service_when_the_program_is_paused_while_it_stands_still_should_look_again_after_it() {
    // Arrange
    let (debugged, _program) = let_run_after_break_all(Some(Duration::ZERO)).expect("the program runs on");
    let was_told = pass_until(&debugged, is_standing_still);

    // Act
    let pausing = debugged.command(DebugService::pause);
    let is_paused = debugged.wait_for_state("paused");
    let while_paused = debugged.session();
    let resuming = debugged.command(DebugService::resume);
    let is_running = debugged.wait_for_state("running");
    let after_continue = debugged.session();
    let is_told_again = pass_until(&debugged, is_standing_still);

    // Assert
    assert_eq!((was_told, pausing, is_paused, resuming, is_running), (true, Ok(()), true, Ok(()), true));
    assert_eq!((while_paused.get("isStandingStill"), after_continue.get("isStandingStill")), (None, None::<&Value>));
    assert!(is_told_again, "session: {}", debugged.session());
}

/// Covers DEBUGRUN-130: the debugger is asked once the time of the spec has passed since the program was let run, and not before.
#[test]
fn debug_service_when_the_program_was_let_run_after_break_all_should_ask_after_a_while() {
    // Arrange
    let (debugged, program) = let_run_after_break_all(Some(Duration::ZERO)).expect("the program runs on");
    let moment = Duration::from_millis(1);

    // Act
    debugged.shell.context.executor().advance_clock(STANDSTILL_LOOK_INTERVAL.saturating_sub(moment));
    debugged.shell.context.run_until_parked();
    let too_early = asked_count(&program);
    debugged.shell.context.executor().advance_clock(moment);
    let is_asked = debugged.wait_until(|_| asked_count(&program) == 1);

    // Assert
    assert_eq!((too_early, is_asked), (0, true));
}

/// Covers DEBUGRUN-130: nothing is said of a program that refuses its calls, as one that runs, waits or sleeps does, nor of one whose processor time is not
/// known or that was never paused by Break All.
#[test]
fn debug_service_when_nothing_shows_a_standstill_should_say_nothing() {
    for (case, expected_count) in [("refuses", 1), ("time unknown", 0), ("no Break All", 0)] {
        // Arrange
        let processor_time = if case == "time unknown" { None } else { Some(Duration::ZERO) };
        let debugged = DebuggedShell::new().expect("the shell can be set up");
        debugged.command(|service, _| service.set_processor_clock(Arc::new(clock_at(processor_time))));
        let program = debugged.begin_running(1).expect("the program runs");
        if case == "no Break All" {
            program.pause("breakpoint");
            assert!(debugged.wait_for_state("paused"), "{case}");
            assert_eq!(debugged.command(DebugService::resume), Ok(()), "{case}");
            assert!(debugged.wait_for_state("running"), "{case}");
        } else {
            break_all_and_continue(&debugged).expect("the program runs on");
        }
        debugged.fake_adapter.refuse("stackTrace", "the process is not stopped");
        debugged.shell.set_status(UNTOUCHED);

        // Act
        if expected_count > 0 {
            assert!(pass_until(&debugged, |_| asked_count(&program) > 0), "{case}: the debugger is asked");
        }
        pass_long(&debugged, &program);

        // Assert
        assert_eq!((asked_count(&program), is_standing_still(&debugged)), (expected_count, false), "{case}");
        assert_eq!(debugged.shell.status(), UNTOUCHED, "{case}");
    }
}

/// Covers DEBUGRUN-130: without another clock the operating system tells the processor time, which is known of a process that runs and of no other.
#[test]
fn debug_service_when_no_clock_was_given_should_ask_the_operating_system() {
    for (process_id, is_known) in [(process::id(), true), (u32::MAX, false)] {
        // Arrange
        let debugged = DebuggedShell::new().expect("the shell can be set up");
        let program = debugged.begin_running(1).expect("the program runs");
        program.report("process", json!({"name": "Shop.App.dll", "systemProcessId": process_id, "isLocalProcess": true, "startMethod": "launch"}));
        assert!(debugged.wait_until(|waiting| waiting.session().get("processId") == Some(&json!(process_id))), "the process is told");
        break_all_and_continue(&debugged).expect("the program runs on");

        // Act
        if is_known {
            pass_until(&debugged, |_| asked_count(&program) > 0);
        } else {
            pass_long(&debugged, &program);
        }

        // Assert
        assert_eq!(asked_count(&program) > 0, is_known, "process {process_id}");
    }
}
