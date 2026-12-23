//! Integration tests for [`DebugSession`] with a debugger that cannot be trusted: one that stops answering at each moment of a session, and one whose
//! call stack is very deep or cannot be (specs/debugger/running-and-stepping.md, DEBUGRUN-026 and DEBUGRUN-056).

use std::{collections::BTreeMap, time::Duration};

use rustide_debug_adapter::{
    AdapterRequest, DebuggedThreadId, LaunchRequest,
    fixtures::{FakeAdapterProcess, FakeDebugAdapter, FakeDebuggedProgram, ReceivedMessage},
};
use rustide_workspace::{DebugSession, DebugSessionEnd, DebugSessionState, DebugStepKind, PausedFrames};
use serde_json::{Value, json};

use crate::debug_session::DrivenSession;

/// A time limit for requests that are never answered, so that a test does not wait the 20 seconds of DEBUGRUN-026.
const SHORT_TIME_LIMIT: Duration = Duration::from_millis(20);

/// How many frames of a paused thread Rustide asks for and lists, as DEBUGRUN-056 has it.
const NEWEST_FRAMES: usize = 1_000;

/// What a test tells a session to do.
#[derive(Debug, Clone, Copy)]
enum Told {
    /// To pause the program.
    Pause,
    /// To let the program run on.
    Resume,
    /// To step over a call.
    Step,
}

/// Returns the program that the sessions of these tests debug, pausing at its first statement when `should_stop_at_entry` says so.
fn launch(should_stop_at_entry: bool) -> LaunchRequest {
    LaunchRequest {
        program: "Shop.App.dll".to_owned(),
        arguments: Vec::new(),
        working_directory: "shop".to_owned(),
        environment: BTreeMap::new(),
        should_stop_at_entry,
        is_limited_to_user_code: true,
        should_step_over_properties: true,
    }
}

/// Returns the frame number `depth` of a method that calls itself, counted from the newest, as the protocol writes a frame.
fn deep_frame(depth: usize) -> Value {
    let source = json!({"name": "Recursion.cs", "path": "shop/Recursion.cs"});
    json!({
        "id": depth, "name": format!("Shop.App.Recursion.Descend({depth})"), "line": 7, "column": 9, "endLine": 7, "endColumn": 30, "moduleId": "m",
        "source": source,
    })
}

/// Tells the session of `driven` to do `told`, and returns whether the session took it.
fn tell(driven: &mut DrivenSession, told: Told) -> bool {
    let step = match told {
        Told::Pause => driven.session.pause().ok(),
        Told::Resume => driven.session.resume().ok(),
        Told::Step => driven.session.step(DebugStepKind::Over).ok(),
    };
    step.map(|taken| driven.take(taken)).is_some()
}

/// Returns whether the program of `session` has ended, however it did.
fn has_ended(session: &DebugSession) -> bool {
    matches!(session.state(), DebugSessionState::Ended(_))
}

/// Returns whether the program of `session` is paused.
fn is_paused(session: &DebugSession) -> bool {
    matches!(session.state(), DebugSessionState::Paused { .. })
}

/// Starts a session whose program pauses at its first statement, with a debugger that leaves the request for the frames without an answer. Returns the
/// session, the debugger for the test to play from then on, and the number of the request for the frames that waits.
///
/// # Errors
///
/// Returns what did not happen.
fn paused_session_that_waits_for_its_frames() -> Result<(DrivenSession, FakeAdapterProcess, u64), String> {
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.leave_unanswered("stackTrace");
    let client = fake_adapter.client();
    let program = fake_adapter.next_program().ok_or("the client did not start its debugger")?;
    let mut driven = DrivenSession::start(fake_adapter, client, launch(true));
    if !driven.drive_until(is_paused) {
        return Err(format!("the program did not pause: {:?}", driven.session.state()));
    }
    program.wait_for_request(|request| matches!(request, AdapterRequest::StackTrace { .. })).ok_or("the session did not ask for the frames")?;
    let process = program.take_over().ok_or("the debugger is gone")?;
    let sequence = frames_request_of(&process).ok_or("the debugger did not keep the request for the frames")?;
    Ok((driven, process, sequence))
}

/// Returns the number of the last request for frames that `process` received.
fn frames_request_of(process: &FakeAdapterProcess) -> Option<u64> {
    process.received().iter().rev().find_map(|message| match message {
        ReceivedMessage::Request { sequence, request: AdapterRequest::StackTrace { .. } } => Some(*sequence),
        ReceivedMessage::Request { .. } | ReceivedMessage::Refusal { .. } => None,
    })
}

/// Returns the requests for frames that the debugger of `program` received, each as the thread, the first frame and the number of frames it asked for.
fn frames_asked_of(program: &FakeDebuggedProgram) -> Vec<(DebuggedThreadId, u32, u32)> {
    let frames_of = |request: AdapterRequest| {
        if let AdapterRequest::StackTrace { thread_id, first_frame, frame_limit } = request { Some((thread_id, first_frame, frame_limit)) } else { None }
    };
    program.requests().into_iter().filter_map(frames_of).collect()
}

/// Covers DEBUGRUN-026: a debugger that leaves a request without an answer for the time limit does not answer, at whichever moment of the session that is.
/// The session ends as failed and says why, and the connection to the debugger is closed, which ends its process. The debugger answers nothing from the
/// moment the test takes it over, and the limit is short only from then on, so that no answer has to be faster than a short limit.
#[test]
fn debug_session_when_the_debugger_stops_answering_should_end_as_failed_and_close_the_connection() {
    // Arrange
    let cases = [
        ("the running program is to pause", false, Told::Pause),
        ("the paused program is to run on", true, Told::Resume),
        ("the paused program is to take a step", true, Told::Step),
    ];

    for (case, is_paused_first, told) in cases {
        let fake_adapter = FakeDebugAdapter::answering();
        let client = fake_adapter.client();
        let program = fake_adapter.next_program().expect("the client starts its debugger");
        let mut driven = DrivenSession::start(fake_adapter, client.clone(), launch(is_paused_first));
        let is_there = driven.drive_until(|session| if is_paused_first { is_paused(session) } else { session.state() == &DebugSessionState::Running });
        let mut process = program.take_over().expect("the debugger is still there");

        // Act
        let is_told = tell(&mut driven, told);
        client.set_answer_time_limit(SHORT_TIME_LIMIT);
        let is_over = driven.drive_until(has_ended);

        // Assert
        assert_eq!((is_there, is_told, is_over), (true, true, true), "{case}: state: {:?}", driven.session.state());
        assert!(
            matches!(driven.session.state(), DebugSessionState::Ended(DebugSessionEnd::DebuggerFailed { reason }) if !reason.trim().is_empty()),
            "{case}: state: {:?}",
            driven.session.state()
        );
        assert!(process.wait_until_closed(), "{case}: the connection to the debugger is still open");
    }
}

/// Covers DEBUGRUN-056: of a call stack of 5,000 frames the session asks for the newest 1,000 of the thread that paused and for no more, lists those, and
/// knows how many the debugger has, which is what lets the Call Stack say how many it does not list.
#[test]
fn debug_session_when_the_call_stack_is_very_deep_should_ask_for_the_newest_1000_frames_and_no_more() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.set_frames((0..5_000).map(deep_frame).collect());
    let client = fake_adapter.client();
    let program = fake_adapter.next_program().expect("the client starts its debugger");
    let mut driven = DrivenSession::start(fake_adapter, client, launch(true));

    // Act
    let has_listed =
        driven.drive_until(|session| matches!(session.frames(), PausedFrames::Listed { frames, .. } if frames.len() >= NEWEST_FRAMES) || has_ended(session));

    // Assert
    let listed = match driven.session.frames() {
        PausedFrames::Listed { frames, total_count } => {
            Some((frames.len(), frames.first().map(|frame| frame.name.clone()), frames.last().map(|frame| frame.name.clone()), *total_count))
        }
        PausedFrames::Unknown | PausedFrames::Refused { .. } => None,
    };
    let newest = Some("Shop.App.Recursion.Descend(0)".to_owned());
    let oldest_listed = Some("Shop.App.Recursion.Descend(999)".to_owned());
    assert_eq!((has_listed, listed), (true, Some((NEWEST_FRAMES, newest, oldest_listed, Some(5_000)))), "state: {:?}", driven.session.state());
    let asked = frames_asked_of(&program);
    assert!(!asked.is_empty(), "the debugger was not asked for the frames");
    for (thread_id, first_frame, frame_limit) in asked {
        let end = u64::from(first_frame).saturating_add(u64::from(frame_limit));
        assert_eq!(thread_id, DebuggedThreadId::new(1), "the frames of another thread than the one that paused were asked for");
        assert!(frame_limit >= 1 && end <= 1_000, "frames beyond the newest 1,000 were asked for: {frame_limit} from {first_frame} on");
    }
}

/// Covers DEBUGRUN-056 and DEBUGRUN-026. The specification does not say what becomes of a debugger that lists more frames than it was asked for, or whose
/// total cannot be. Whichever it is, the session neither hangs nor ends in a way that nobody reported: when the program then ends by itself, the session
/// has ended with it, or it had ended before because the debugger failed.
#[test]
fn handle_answer_when_the_debugger_lists_frames_that_cannot_be_should_still_end_as_the_debugger_reports() {
    // Arrange
    let cases = [
        ("five times the frames that were asked for", 5_000, json!(5_000)),
        ("more frames than were asked for, without a total", 5_000, Value::Null),
        ("a total smaller than the frames it lists", 3, json!(1)),
        ("a total of zero beside frames", 3, json!(0)),
        ("the largest total that a number holds", 3, json!(u64::MAX)),
        ("a negative total", 3, json!(-1)),
        ("a total with a fraction", 3, json!(2.5)),
    ];

    for (case, frame_count, total) in cases {
        let (mut driven, mut process, sequence) = paused_session_that_waits_for_its_frames().expect("the session waits for its frames");
        let mut body = json!({"stackFrames": (0..frame_count).map(deep_frame).collect::<Vec<Value>>()});
        if !total.is_null() {
            body["totalFrames"] = total;
        }

        // Act
        let is_answered = process.respond(sequence, "stackTrace", &body).is_ok();
        let has_exited = process.send_event("exited", &json!({"exitCode": 3})).and_then(|()| process.send_event("terminated", &json!({}))).is_ok();
        let is_over = driven.drive_until(has_ended);

        // Assert
        assert!(is_over, "{case}: the session goes on: {:?}, answered: {is_answered}, exited: {has_exited}", driven.session.state());
        let is_reported =
            matches!(driven.session.state(), DebugSessionState::Ended(DebugSessionEnd::Exited { exit_code: Some(3) } | DebugSessionEnd::DebuggerFailed { .. }));
        assert!(is_reported, "{case}: state: {:?}", driven.session.state());
    }
}
