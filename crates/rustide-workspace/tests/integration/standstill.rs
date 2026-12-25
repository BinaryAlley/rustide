//! Integration tests for how a session notices that the program stands still because of the debugger (specs/debugger/running-and-stepping.md, DEBUGRUN-130).
//! The debugger that answers by itself lists the calls also of a program that runs, as the real one does when it has stopped the program once too often, until
//! a test makes it refuse them.

use std::time::Duration;

use rustide_debug_adapter::{
    AdapterRequest, SourceFile,
    fixtures::{FakeDebugAdapter, FakeDebuggedProgram},
};
use rustide_workspace::{
    BreakpointId, BreakpointSettings, DebugSession, DebugSessionError, DebugSessionEvent, DebugSessionState, DebugSessionStep, DebugStepKind, HitComparison,
    HitCondition, LineBreakpoint, RunDestination,
};
use serde_json::json;

use crate::{
    breakpoint_settings::{CART, DebuggedCart, LINE, launch},
    debug_session::DrivenSession,
};

/// A command of the session that lets the paused program run.
type SessionCommand = fn(&mut DebugSession) -> Result<DebugSessionStep, DebugSessionError>;

/// The processor time that a program which stands still has used.
const USED: Option<Duration> = Some(Duration::from_millis(1_500));

/// How many looks find out that a program stands still: one for each of the 20 answers, and one that sees that nothing has happened since the last.
const LOOK_COUNT: usize = 21;

/// Starts a program.
///
/// # Errors
///
/// Returns what did not happen.
fn start_running() -> Result<(DrivenSession, FakeDebuggedProgram), String> {
    let fake_adapter = FakeDebugAdapter::answering();
    let client = fake_adapter.client();
    let program = fake_adapter.next_program().ok_or("the client did not start its debugger")?;
    let mut driven = DrivenSession::start(fake_adapter, client, launch());
    let is_running = driven.drive_until(|session| session.state() == &DebugSessionState::Running);
    // The debugger names the thread before that, by which it is asked.
    program.write("stdout", "started\n");
    if is_running && driven.drive_until_happened(|event| matches!(event, DebugSessionEvent::Output { .. })) {
        Ok((driven, program))
    } else {
        Err(format!("the program does not run: {:?}", driven.session.state()))
    }
}

/// Runs `command`, which lets the paused program run, and brings the session what the debugger answers.
///
/// # Errors
///
/// Returns what did not happen.
fn let_run(driven: &mut DrivenSession, command: SessionCommand) -> Result<(), String> {
    let step = command(&mut driven.session).map_err(|error| error.to_string())?;
    driven.take(step);
    let is_running = driven.drive_until(|session| session.state() == &DebugSessionState::Running);
    driven.settle();
    if is_running { Ok(()) } else { Err(format!("the program does not run on: {:?}", driven.session.state())) }
}

/// Pauses the running program with Break All.
///
/// # Errors
///
/// Returns what did not happen.
fn break_all(driven: &mut DrivenSession) -> Result<(), String> {
    let step = driven.session.pause().map_err(|error| error.to_string())?;
    driven.take(step);
    let is_paused = driven.drive_until(|session| matches!(session.state(), DebugSessionState::Paused { .. }));
    driven.settle();
    if is_paused { Ok(()) } else { Err(format!("the program is not paused: {:?}", driven.session.state())) }
}

/// Starts a program that is let run on after a Break All.
///
/// # Errors
///
/// Returns what did not happen.
fn start_let_run_after_break_all() -> Result<(DrivenSession, FakeDebuggedProgram), String> {
    let (mut driven, program) = start_running()?;
    break_all(&mut driven)?;
    let_run(&mut driven, DebugSession::resume)?;
    Ok((driven, program))
}

/// Looks `count` times whether the program of `driven` stands still, each time when the session wants it, and returns how often it wanted that.
fn look(driven: &mut DrivenSession, count: usize, processor_time: Option<Duration>) -> usize {
    (0..count).take_while(|_| driven.look_for_standstill(processor_time)).count()
}

/// Returns how often the debugger of `program` was asked for one call, as only a look does.
fn asked_count(program: &FakeDebuggedProgram) -> usize {
    program.requests().iter().filter(|request| matches!(request, AdapterRequest::StackTrace { frame_limit: 1, .. })).count()
}

/// Returns how often the session of `driven` has told that the program stands still or does so no longer.
fn told_count(driven: &DrivenSession) -> usize {
    driven.events.iter().filter(|event| **event == DebugSessionEvent::StandstillChanged).count()
}

/// Covers DEBUGRUN-130: without a Break All nobody looks. After one somebody has to after Continue, a step and Run To Cursor, and again after the next one when
/// the program has paused before it was seen to run.
#[test]
fn session_when_the_program_is_let_run_should_want_a_look_only_after_a_break_all() {
    let commands: [(&str, SessionCommand); 3] = [
        ("continue", DebugSession::resume),
        ("step", |session| session.step(DebugStepKind::Over)),
        ("run to a place", |session| {
            session.run_to(RunDestination { source: SourceFile { name: "Cart.cs".to_owned(), path: CART.to_owned() }, line: 30, is_forced: false })
        }),
    ];
    for (command, run) in commands {
        // Arrange
        let (mut driven, program) = start_running().expect("the program runs");
        let is_paused = |session: &DebugSession| matches!(session.state(), DebugSessionState::Paused { .. });

        // Act
        program.pause("breakpoint");
        assert!(driven.drive_until(is_paused), "{command}: the program pauses at the breakpoint");
        driven.settle();
        let_run(&mut driven, run).expect("the program runs on");
        let without = driven.should_look;
        program.pause("breakpoint");
        // A step pauses the program by itself.
        assert!(driven.drive_until(is_paused), "{command}: the program pauses again");
        driven.settle();
        let_run(&mut driven, DebugSession::resume).expect("the program runs on");
        break_all(&mut driven).expect("the program pauses");
        let_run(&mut driven, run).expect("the program runs on");
        let after_break_all = driven.should_look;
        driven.should_look = false;
        program.pause("breakpoint");
        assert!(driven.drive_until(is_paused), "{command}: the program pauses");
        driven.settle();
        let_run(&mut driven, DebugSession::resume).expect("the program runs on");

        // Assert
        assert_eq!((without, after_break_all, driven.should_look), (false, true, true), "{command}");
    }
}

/// Covers DEBUGRUN-130 and BREAKPOINT-082: the session lets the program go on by itself at a breakpoint whose condition does not hold, after which it can stand
/// still as after Continue.
#[test]
fn session_when_it_lets_the_program_go_on_at_a_breakpoint_should_want_a_look_again() {
    // Arrange
    let hit_condition = HitCondition::new(HitComparison::AtLeast, 100).ok();
    let breakpoint = LineBreakpoint { id: BreakpointId::new(1), line: LINE, settings: BreakpointSettings { hit_condition, ..BreakpointSettings::default() } };
    let mut cart = DebuggedCart::start(vec![breakpoint], |_| {}).expect("the program runs");
    break_all(&mut cart.driven).expect("the program pauses");
    let_run(&mut cart.driven, DebugSession::resume).expect("the program runs on");
    cart.driven.should_look = false;

    // Act
    cart.program.pause("breakpoint");
    let (driven, program) = (&mut cart.driven, &cart.program);
    let count_resumes = || program.requests().iter().filter(|request| matches!(request, AdapterRequest::Resume { .. })).count();
    driven.drive_until(|_| count_resumes() > 1);
    driven.settle();

    // Assert
    assert_eq!((count_resumes(), driven.should_look), (2, true));
    assert_eq!(driven.session.state(), &DebugSessionState::Running);
}

/// Covers DEBUGRUN-130: the first refusal shows that the program runs, at once or after some answers. Then nobody looks any more, also not after the next
/// Continue, until there was another Break All.
#[test]
fn look_for_standstill_when_the_debugger_refuses_the_calls_should_end_with_nothing_told() {
    for answered_count in [0, 5, 20] {
        // Arrange
        let (mut driven, program) = start_let_run_after_break_all().expect("the program runs on");
        look(&mut driven, answered_count, USED);
        driven.fake_adapter.refuse("stackTrace", "the process is not stopped");

        // Act
        let wanted_count = look(&mut driven, 5, USED);
        program.pause("breakpoint");
        assert!(driven.drive_until(|session| matches!(session.state(), DebugSessionState::Paused { .. })), "the program pauses");
        driven.settle();
        let_run(&mut driven, DebugSession::resume).expect("the program runs on");

        // Assert
        // The look after the last of 20 answers sees that the program stands still before the debugger is asked again, and that turns out to be wrong.
        let expected_told = if answered_count == 20 { 2 } else { 0 };
        assert_eq!((wanted_count, driven.should_look, asked_count(&program)), (1, false, answered_count + 1), "after {answered_count}");
        assert_eq!((driven.session.is_standing_still(), told_count(&driven)), (false, expected_told), "after {answered_count}");
    }
}

/// Covers DEBUGRUN-130: after 20 answers in a row the program is found to stand still, not before, and that is told once. Somebody goes on looking.
#[test]
fn look_for_standstill_when_the_debugger_answers_20_times_should_tell_it_once() {
    // Arrange
    let (mut driven, _program) = start_let_run_after_break_all().expect("the program runs on");

    // Act
    look(&mut driven, LOOK_COUNT - 1, USED);
    let before = (driven.session.is_standing_still(), told_count(&driven));
    look(&mut driven, 1, USED);
    let then = (driven.session.is_standing_still(), told_count(&driven));
    let wanted_count = look(&mut driven, 30, USED);

    // Assert
    assert_eq!((before, then), ((false, 0), (true, 1)));
    assert_eq!((wanted_count, driven.session.is_standing_still(), told_count(&driven)), (30, true, 1));
    assert_eq!(driven.session.state(), &DebugSessionState::Running, "the state is what the debugger says");
}

/// Covers DEBUGRUN-130: whatever the debugger reports of the program begins the count anew, and shows a program that was found to stand still to run. That the
/// program runs on, which the debugger says of every Continue, does not.
#[test]
fn handle_event_when_something_of_the_program_is_reported_should_begin_the_count_anew() {
    for (case, count_before, expected_told) in [("just before", LOOK_COUNT - 1, 0), ("afterwards", LOOK_COUNT, 2)] {
        // Arrange
        let (mut driven, program) = start_let_run_after_break_all().expect("the program runs on");
        program.report("continued", json!({"threadId": 1, "allThreadsContinued": true}));
        look(&mut driven, count_before, USED);
        driven.events.retain(|event| !matches!(event, DebugSessionEvent::Output { .. }));

        // Act
        program.write("stdout", "still here\n");
        let is_written = driven.drive_until_happened(|event| matches!(event, DebugSessionEvent::Output { .. }));
        look(&mut driven, LOOK_COUNT - 1, USED);
        let told = (driven.session.is_standing_still(), told_count(&driven));
        look(&mut driven, 1, USED);

        // Assert
        assert_eq!((is_written, told), (true, (false, expected_told)), "{case}");
        assert!(driven.session.is_standing_still(), "{case}: it stands still in the end");
    }
}

/// Covers DEBUGRUN-130: the debugger says of every Continue that the program runs on, by an event that can come after the answer. That is no sign of life.
#[test]
fn handle_event_when_the_debugger_says_that_the_program_runs_on_should_count_on() {
    // Arrange
    let (mut driven, program) = start_let_run_after_break_all().expect("the program runs on");
    look(&mut driven, LOOK_COUNT - 1, USED);
    let breakpoint = json!({"reason": "changed", "breakpoint": {"id": 70, "line": 3, "verified": true}});
    let events = driven.session.adapter_events();

    // Act
    program.report("continued", json!({"threadId": 1, "allThreadsContinued": true}));
    program.report("breakpoint", breakpoint);
    // The first is that of the Continue itself.
    for _ in 0..3 {
        let event = driven.fake_adapter.next_event(&events).expect("the debugger reports it");
        let step = driven.session.handle_event(event);
        driven.take(step);
    }
    look(&mut driven, 1, USED);

    // Assert
    assert_eq!((driven.session.is_standing_still(), told_count(&driven)), (true, 1));
}

/// Covers DEBUGRUN-130: a program that uses processor time is never called stuck, however often the debugger answers.
#[test]
fn look_for_standstill_when_the_program_uses_processor_time_should_never_tell_it() {
    // Arrange
    let (mut driven, _program) = start_let_run_after_break_all().expect("the program runs on");

    // Act
    let times = (0..100_u64).map(|look| Some(Duration::from_millis(look / 15)));
    let wanted_count = times.take_while(|time| driven.look_for_standstill(*time)).count();

    // Assert
    assert_eq!((wanted_count, driven.session.is_standing_still(), told_count(&driven)), (100, false, 0));
}

/// Covers DEBUGRUN-130: when the processor time is not known, the debugger is not asked, nothing is said, and nobody looks until the next Continue.
#[test]
fn look_for_standstill_when_the_processor_time_is_unknown_should_ask_nothing() {
    // Arrange
    let (mut driven, program) = start_let_run_after_break_all().expect("the program runs on");

    // Act
    let wanted_count = look(&mut driven, LOOK_COUNT, None);
    let asked = asked_count(&program);
    program.pause("breakpoint");
    assert!(driven.drive_until(|session| matches!(session.state(), DebugSessionState::Paused { .. })), "the program pauses");
    let_run(&mut driven, DebugSession::resume).expect("the program runs on");

    // Assert
    assert_eq!((wanted_count, asked, told_count(&driven)), (1, 0, 0));
    assert!(driven.should_look, "it can be known then");
}

/// Covers DEBUGRUN-130: when the session is stopped, or the program pauses, nobody looks any more, a look that comes late asks nothing, and the program is no
/// longer said to stand still.
#[test]
fn look_for_standstill_when_the_program_no_longer_runs_should_do_nothing() {
    for is_stopped in [true, false] {
        // Arrange
        let (mut driven, program) = start_let_run_after_break_all().expect("the program runs on");
        look(&mut driven, LOOK_COUNT, USED);
        let was_standing_still = driven.session.is_standing_still();
        let asked_before = asked_count(&program);

        // Act
        if is_stopped {
            let step = driven.session.stop();
            driven.take(step);
        } else {
            break_all(&mut driven).expect("the program pauses");
        }
        driven.should_look = false;
        driven.look_for_standstill(USED);

        // Assert
        assert!(was_standing_still, "is stopped: {is_stopped}");
        assert_eq!((driven.session.is_standing_still(), driven.should_look), (false, false), "is stopped: {is_stopped}");
        assert_eq!(asked_count(&program), asked_before, "is stopped: {is_stopped}");
    }
}

/// Covers DEBUGRUN-130: an answer to a look that was asked for before the program paused says nothing of the program that runs on from there.
#[test]
fn handle_answer_when_the_program_has_paused_since_should_not_count_it() {
    // Arrange
    let (mut driven, _program) = start_let_run_after_break_all().expect("the program runs on");
    look(&mut driven, LOOK_COUNT - 2, USED);
    let late = driven.session.look_for_standstill(USED);
    break_all(&mut driven).expect("the program pauses");
    let_run(&mut driven, DebugSession::resume).expect("the program runs on");

    // Act
    driven.should_look = false;
    driven.take(late);
    driven.settle();
    let is_wanted_twice = driven.should_look;
    driven.should_look = true;
    look(&mut driven, LOOK_COUNT - 1, USED);

    // Assert
    assert_eq!((is_wanted_twice, driven.session.is_standing_still()), (false, false));
}
