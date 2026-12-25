//! Behavior tests for a debugger that cannot be trusted, as the commands and the states of a session show it (specs/debugger/running-and-stepping.md,
//! DEBUGRUN-026, DEBUGRUN-027 and DEBUGRUN-056): its process ends at each moment of a session, it writes what is no message, it no longer answers, and its
//! call stack is very deep. Each time the session ends as the specification says, or goes on as it says, and the rest of Rustide goes on.

use std::io;

use rustide_commands::CommandOutcome;
use rustide_debug_adapter::{
    AdapterRequest, DebuggedThreadId,
    fixtures::{FakeAdapterProcess, FakeDebugAdapter, FakeDebuggedProgram, ReceivedMessage},
};
use serde_json::{Value, json};

use crate::debugging_shell::{BREAK_ALL, CONTINUE, DebuggingShell, MAIN_THREAD, SESSION_COMMANDS, START, STEP_INTO, STEP_OUT, STEP_OVER, STOP_DEBUGGING};

/// Whether each of [`SESSION_COMMANDS`] is enabled without a session, as the table of DEBUGRUN-075 says.
const ENABLED_WITHOUT_A_SESSION: [bool; 7] = [true, false, false, false, true, true, false];

/// What a debugger that the test plays writes to its client.
type Written = fn(&mut FakeAdapterProcess) -> io::Result<()>;

/// Returns the reason that `session`, the state `debug.session`, gives for the end of the last session; empty when it gives none.
fn reason_of(session: &Value) -> String {
    session.pointer("/lastEnd/reason").and_then(Value::as_str).unwrap_or_default().to_owned()
}

/// Returns what the state `debug.session` tells when the session of start 1 has ended because its debugger failed, as DEBUGRUN-076 has it, with the reason
/// that `session` gives.
fn failed_end(session: &Value) -> Value {
    json!({ "state": "stopped", "lastEnd": { "startNumber": 1, "how": "debuggerFailed", "reason": reason_of(session) } })
}

/// Returns which of [`SESSION_COMMANDS`] are enabled.
fn enabled(debugging: &DebuggingShell) -> [bool; 7] {
    SESSION_COMMANDS.map(|id| debugging.shell.is_enabled(id))
}

/// Returns whether `request` asks for frames of a thread.
const fn is_for_frames(request: &AdapterRequest) -> bool {
    matches!(request, AdapterRequest::StackTrace { .. })
}

/// Returns the number of the first request for frames that `process` received.
fn frames_request_of(process: &FakeAdapterProcess) -> Option<u64> {
    process.received().iter().find_map(|message| match message {
        ReceivedMessage::Request { sequence, request: AdapterRequest::StackTrace { .. } } => Some(*sequence),
        ReceivedMessage::Request { .. } | ReceivedMessage::Refusal { .. } => None,
    })
}

/// Returns the frame number `depth` of a method that calls itself, counted from the newest, as the protocol writes a frame.
fn deep_frame(depth: usize) -> Value {
    let source = json!({"name": "Recursion.cs", "path": "shop/Recursion.cs"});
    json!({
        "id": depth, "name": format!("Shop.App.Recursion.Descend({depth})"), "line": 7, "column": 9, "endLine": 7, "endColumn": 30, "moduleId": "m",
        "source": source,
    })
}

/// Covers DEBUGRUN-026, DEBUGRUN-076 and DEBUGRUN-077: when the debugger's process ends while the program is paused, the session ends and tells that the
/// debugger failed, with the reason and nothing of the pause; the start has ended without an exit code; and Rustide goes on: the commands are enabled as
/// without a session, and the next session starts and runs.
#[test]
fn session_when_the_debugger_ends_while_the_program_is_paused_should_end_as_failed_and_let_the_next_session_start() {
    // Arrange
    let (debugging, program) = DebuggingShell::in_state("paused").expect("the session gets into the state");
    let program = program.expect("a paused session has a program");

    // Act
    program.crash();
    let has_ended = debugging.wait_for_session("stopped");
    let session = debugging.session();
    let has_start_ended = debugging.wait_for_start("ended");
    let start = debugging.newest_start();
    let enabled_after = enabled(&debugging);
    let next = debugging.start_running();

    // Assert
    assert!(has_ended, "the session goes on: {session}");
    assert!(!reason_of(&session).trim().is_empty(), "the end has no reason: {session}");
    assert_eq!(session, failed_end(&session));
    assert!(has_start_ended, "the start goes on: {start}");
    assert_eq!((start.get("number"), start.get("exitCode")), (Some(&json!(1)), None), "the program did not end by itself");
    assert_eq!(enabled_after, ENABLED_WITHOUT_A_SESSION);
    assert!(next.is_ok(), "the next session does not run: {next:?}");
    let next_session = debugging.session();
    assert_eq!((next_session.get("state"), next_session.get("startNumber")), (Some(&json!("running")), Some(&json!(2))));
}

/// Covers DEBUGRUN-026 and DEBUGRUN-076: when the debugger's process ends while the request of a command still waits for its answer, the session ends and
/// tells that the debugger failed. Until then the state is the one that the debugger last told: what a command asked for is never shown as done (AGENTS.md
/// rule 30).
#[test]
fn session_when_the_debugger_ends_while_a_command_waits_for_its_answer_should_end_as_failed() {
    // Arrange
    let cases = [
        ("running", BREAK_ALL, "pause"),
        ("paused", CONTINUE, "continue"),
        ("paused", STEP_INTO, "stepIn"),
        ("paused", STEP_OVER, "next"),
        ("paused", STEP_OUT, "stepOut"),
    ];

    for (state, command, unanswered) in cases {
        let fake_adapter = FakeDebugAdapter::answering();
        fake_adapter.leave_unanswered(unanswered);
        let debugging = DebuggingShell::with_debugger(fake_adapter).expect("the shell can be set up");
        let started = if state == "paused" { debugging.start_paused() } else { debugging.start_running() };
        let program = started.expect("the session gets into the state");
        let before = debugging.session();

        // Act
        let outcome = debugging.shell.run(command);
        // The application has to work while the request is waited for: Break All asks for the threads first, and asks to pause when their answer is in.
        let is_asked = debugging.shell.wait_until(|_| program.requests().iter().any(|request| request.command() == unanswered));
        debugging.shell.settle();
        let while_waiting = debugging.session();
        program.crash();
        let has_ended = debugging.wait_for_session("stopped");

        // Assert
        assert!(is_asked, "{command}: the debugger was not asked: {outcome:?}, {program:?}");
        assert_eq!((before.get("state"), &while_waiting), (Some(&json!(state)), &before), "{command}: the debugger has not said that anything changed");
        let session = debugging.session();
        assert!(has_ended, "{command}: the session goes on: {session}");
        assert!(!reason_of(&session).trim().is_empty(), "{command}: the end has no reason: {session}");
        assert_eq!(session, failed_end(&session), "{command}");
        assert_eq!(enabled(&debugging), ENABLED_WITHOUT_A_SESSION, "{command}");
    }
}

/// Covers DEBUGRUN-076 and DEBUGRUN-077 with open question 6, and DEBUGRUN-026: a debugger that goes before it has answered for the first time leaves no
/// session behind. The state `debug.session` stays as it was, without a new `lastEnd`, while the debugger is waited for and after it is gone; the start is
/// not started and says why; and a session can be started again.
#[test]
fn start_when_the_debugger_ends_before_its_first_answer_should_be_not_started_and_leave_the_session_as_it_was() {
    for has_debugged_before in [false, true] {
        // Arrange
        let debugging = DebuggingShell::new().expect("the shell can be set up");
        if has_debugged_before {
            let first = debugging.start_running().expect("the program runs");
            first.exit(0);
            assert!(debugging.wait_for_session("stopped"), "the first session goes on: {}", debugging.session());
        }
        let before = debugging.session();
        debugging.fake_adapter.leave_unanswered("initialize");

        // Act
        let (_, program) = debugging.start_with(START).expect("the debugger is started");
        let is_asked = program.wait_for_request(|request| matches!(request, AdapterRequest::Initialize { .. })).is_some();
        debugging.shell.settle();
        let while_waiting = debugging.session();
        program.crash();
        let is_not_started = debugging.wait_for_start("notStarted");
        debugging.shell.settle();

        // Assert
        let start = debugging.newest_start();
        assert!(is_asked && is_not_started, "debugged before: {has_debugged_before}: the start goes on: {start}");
        assert!(start.get("reason").and_then(Value::as_str).is_some_and(|reason| !reason.trim().is_empty()), "the start has no reason: {start}");
        let told = (start.get("withDebugger"), start.get("processId"), start.get("exitCode"), debugging.is_starting());
        assert_eq!(told, (Some(&json!(true)), None, None, Some(false)), "debugged before: {has_debugged_before}");
        let expected = if has_debugged_before {
            json!({ "state": "stopped", "lastEnd": { "startNumber": 1, "how": "exited", "exitCode": 0 } })
        } else {
            json!({ "state": "stopped" })
        };
        assert_eq!(before, expected, "debugged before: {has_debugged_before}");
        assert_eq!(while_waiting, before, "debugged before: {has_debugged_before}: a debugger that has not answered yet has no session");
        assert_eq!(debugging.session(), before, "debugged before: {has_debugged_before}: there was no session, so none has ended");
        assert!(debugging.shell.is_enabled(START), "debugged before: {has_debugged_before}: a session can be started again");
    }
}

/// Covers DEBUGRUN-026, DEBUGRUN-076 and DEBUGRUN-077: a debugger that writes what is no message of the protocol has broken down, whether the program runs
/// or is paused. The session ends and tells that the debugger failed, with the reason; the connection to the debugger is closed, which ends its process and
/// the program with it; the start has ended without an exit code; and Rustide goes on: the commands are enabled as without a session, and the next session
/// starts and runs.
#[test]
fn session_when_the_debugger_writes_what_is_no_message_should_end_as_failed_and_end_the_debugger() {
    // Arrange
    let cases: [(&str, Written); 6] = [
        ("text that is no header", |process| process.send_bytes(b"netcoredbg: an internal error has occurred\r\n\r\n")),
        ("a length that is no number", |process| process.send_bytes(b"Content-Length: many\r\n\r\n{}")),
        ("a body that is not JSON", |process| process.send_bytes(b"Content-Length: 5\r\n\r\nhello")),
        ("a message of more than 1 GiB", |process| process.send_bytes(b"Content-Length: 1073741825\r\n\r\n")),
        ("a message of a type that the protocol does not have", |process| process.send_message(&json!({"type": "greeting"}))),
        ("an event with a field of the wrong type", |process| {
            process.send_event("stopped", &json!({"reason": "step", "threadId": "one", "allThreadsStopped": true}))
        }),
    ];

    for state in ["running", "paused"] {
        for (case, write) in cases {
            let (debugging, program) = DebuggingShell::in_state(state).expect("the session gets into the state");
            let mut process = program.as_ref().and_then(FakeDebuggedProgram::take_over).expect("the debugger is still there");

            // Act
            let written = write(&mut process);
            let has_ended = debugging.wait_for_session("stopped");

            // Assert
            let session = debugging.session();
            assert!(has_ended, "{state}, {case}: the session goes on: {session}, written: {written:?}");
            assert!(!reason_of(&session).trim().is_empty(), "{state}, {case}: the end has no reason: {session}");
            assert_eq!(session, failed_end(&session), "{state}, {case}");
            assert!(process.wait_until_closed(), "{state}, {case}: the connection to the debugger is still open");
            assert!(debugging.wait_for_start("ended"), "{state}, {case}: the start goes on: {}", debugging.newest_start());
            assert_eq!(debugging.newest_start().get("exitCode"), None, "{state}, {case}: the program did not end by itself");
            assert_eq!(enabled(&debugging), ENABLED_WITHOUT_A_SESSION, "{state}, {case}");
            let next = debugging.start_running();
            assert!(next.is_ok(), "{state}, {case}: the next session does not run: {next:?}");
            assert_eq!(debugging.session().get("startNumber"), Some(&json!(2)), "{state}, {case}");
        }
    }
}

/// Covers DEBUGRUN-026 and DEBUGRUN-025: an event of more than 16 MiB is left out, whether the program runs or is paused. The session goes on as it was, and
/// the output "Debug" says once in a session that a message was too long, however many there are. The next session says it again.
#[test]
fn session_when_the_debugger_sends_events_that_are_too_long_should_go_on_and_say_so_once() {
    // Arrange
    let long_event = json!({"category": "stdout", "output": "a".repeat(17_000_000)});
    // What the debugger tells behind the long events shows that they have arrived.
    let send_two_and = |debugging: &DebuggingShell, program: &FakeDebuggedProgram, ended_thread: u32| {
        program.report("output", long_event.clone());
        program.report("output", long_event.clone());
        program.report("thread", json!({"reason": "exited", "threadId": ended_thread}));
        debugging.shell.wait_until_shown(|waiting| waiting.lines().iter().any(|line| line.contains(&ended_thread.to_string())))
    };
    let notes = |debugging: &DebuggingShell| debugging.shell.lines().iter().filter(|line| line.contains("too long")).count();

    for state in ["running", "paused"] {
        let (debugging, program) = DebuggingShell::in_state(state).expect("the session gets into the state");
        let program = program.expect("the session has a program");
        let before = debugging.session();

        // Act
        let has_gone_on = send_two_and(&debugging, &program, 7_331);
        let (after, notes_of_the_first) = (debugging.session(), notes(&debugging));
        program.exit(0);
        let has_ended = debugging.wait_for_session("stopped");
        let next = debugging.start_running().expect("the next session runs");
        let has_next_gone_on = send_two_and(&debugging, &next, 7_332);

        // Assert
        assert!(has_gone_on, "{state}: what the debugger tells next does not arrive: {after}");
        assert_eq!(after, before, "{state}");
        assert_eq!(notes_of_the_first, 1, "{state}: the output does not say once that a message was too long");
        assert!(has_ended && has_next_gone_on, "{state}: the next session does not go on: {}", debugging.session());
        assert_eq!(notes(&debugging), 2, "{state}: the output does not say it once for each session");
    }
}

/// Covers DEBUGRUN-026 and DEBUGRUN-076: a pause whose message is too long, however it came to that, is a pause without a reason. The output says
/// that the message was too long, and Continue lets the program run on. An exit code that is too long is told as none.
#[test]
fn session_when_the_pause_and_the_exit_code_are_too_long_should_be_paused_go_on_and_end_without_a_code() {
    // Arrange
    let long = "a".repeat(17_000_000);
    let debugging = DebuggingShell::new().expect("the shell can be set up");
    let program = debugging.start_running().expect("the program runs");

    // Act
    program.report("stopped", json!({"reason": "exception", "threadId": MAIN_THREAD, "text": long, "allThreadsStopped": true}));
    let has_paused = debugging.wait_for_pause(1);
    let paused = debugging.session();
    let note_count = debugging.shell.lines().iter().filter(|line| line.contains("too long")).count();
    let outcome = debugging.shell.run(CONTINUE);
    let runs_on = debugging.wait_for_session("running");
    program.report("exited", json!({"exitCode": 0, "more": long}));
    program.report("terminated", json!({}));
    let has_ended = debugging.wait_for_session("stopped");

    // Assert
    assert!(has_paused && runs_on && has_ended, "paused: {paused}, {outcome:?}, now: {}", debugging.session());
    let told = ["pauseReason", "pausedThread", "pauseText"].map(|field| paused.get(field).cloned());
    assert_eq!((told, note_count), ([Some(json!("unknown")), None, None], 1));
    assert_eq!(debugging.session(), json!({ "state": "stopped", "lastEnd": { "startNumber": 1, "how": "exited" } }));
}

/// Covers DEBUGRUN-022, DEBUGRUN-075, DEBUGRUN-076 and DEBUGRUN-026: Stop Debugging ends the session also when the debugger no longer answers anything. The
/// state tells that the session was stopped, which is how it ended; the debugger is never asked to leave the program running; and the connection to the
/// debugger is closed, which ends its process and the program with it.
#[test]
fn stop_debugging_when_the_debugger_no_longer_answers_should_end_the_session_as_stopped_and_end_the_debugger() {
    for state in ["running", "paused"] {
        // Arrange
        let (debugging, program) = DebuggingShell::in_state(state).expect("the session gets into the state");
        let mut process = program.as_ref().and_then(FakeDebuggedProgram::take_over).expect("the debugger is still there");

        // Act
        let outcome = debugging.shell.run(STOP_DEBUGGING);
        let has_ended = debugging.shell.wait_until(|waiting| waiting.state("debug.session").get("state") == Some(&json!("stopped")));

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{state}");
        assert!(has_ended, "{state}: the session goes on: {}", debugging.session());
        assert_eq!(debugging.session(), json!({ "state": "stopped", "lastEnd": { "startNumber": 1, "how": "stopped" } }), "{state}");
        assert!(process.wait_until_closed(), "{state}: the connection to the debugger is still open");
        let is_left_running =
            |message: &ReceivedMessage| matches!(message, ReceivedMessage::Request { request: AdapterRequest::Disconnect { should_end_program: false }, .. });
        assert!(!process.received().iter().any(is_left_running), "{state}: the program ends with the session: {process:?}");
        assert_eq!(enabled(&debugging), ENABLED_WITHOUT_A_SESSION, "{state}");
    }
}

/// Covers DEBUGRUN-027: the frames of a pause are no longer wanted once the program runs on. A request for them that still waits then is cancelled at the
/// debugger, by its own number, and an answer that comes all the same is dropped: the session runs on as if it had not come. The debugger of this test
/// refuses to cancel, as one that cannot does, which changes nothing either.
#[test]
fn session_when_the_program_runs_on_before_its_frames_came_should_cancel_the_request_and_drop_the_late_answer() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.leave_unanswered("stackTrace");
    let debugging = DebuggingShell::with_debugger(fake_adapter).expect("the shell can be set up");
    let program = debugging.start_paused().expect("the program pauses");
    let is_asked = program.wait_for_request(is_for_frames).is_some();

    // Act
    let outcome = debugging.shell.run(CONTINUE);
    let is_running = debugging.wait_for_session("running");
    let cancellation = program.wait_for_request(|request| matches!(request, AdapterRequest::Cancel { .. }));

    // Assert
    assert!(is_asked && is_running, "the program does not run on: {outcome:?}, {}", debugging.session());
    let mut process = program.take_over().expect("the debugger is still there");
    let frames_request = frames_request_of(&process);
    assert!(frames_request.is_some(), "the debugger did not keep the request for the frames: {process:?}");
    assert_eq!(cancellation, frames_request.map(|request_id| AdapterRequest::Cancel { request_id }), "the request for the frames was not cancelled");
    let running = debugging.session();
    let late = json!({"stackFrames": [deep_frame(0)], "totalFrames": 1});
    let is_answered_late = frames_request.is_some_and(|sequence| process.respond(sequence, "stackTrace", &late).is_ok());
    debugging.shell.settle();
    assert!(is_answered_late, "the client no longer reads");
    assert_eq!(debugging.session(), running, "the late answer changed the session");
}

/// Covers DEBUGRUN-056: with a call stack of 5,000 frames, the debugger is asked for frames of the thread that paused, and never for one beyond the newest
/// 1,000. The session is paused as with any other call stack.
#[test]
fn session_when_the_call_stack_is_very_deep_should_ask_for_no_frame_beyond_the_newest_1000() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.set_frames((0..5_000).map(deep_frame).collect());
    let debugging = DebuggingShell::with_debugger(fake_adapter).expect("the shell can be set up");

    // Act
    let program = debugging.start_paused().expect("the program pauses");
    let is_asked = program.wait_for_request(is_for_frames).is_some();
    debugging.shell.settle();

    // Assert
    assert!(is_asked, "the debugger was not asked for the frames of the pause: {program:?}");
    for request in program.requests() {
        if let AdapterRequest::StackTrace { thread_id, first_frame, frame_limit } = request {
            let end = u64::from(first_frame).saturating_add(u64::from(frame_limit));
            assert_eq!(thread_id, DebuggedThreadId::new(MAIN_THREAD), "the frames of another thread than the one that paused were asked for");
            assert!(frame_limit >= 1 && end <= 1_000, "frames beyond the newest 1,000 were asked for: {frame_limit} from {first_frame} on");
        }
    }
    let session = debugging.session();
    assert_eq!((session.get("state"), session.get("pauseCount")), (Some(&json!("paused")), Some(&json!(1))));
}

/// Covers DEBUGRUN-056 and DEBUGRUN-026: a debugger that refuses to list the frames has sent a message of the protocol, so it has not broken down. The
/// session stays paused, and a step from there ends in the next pause.
#[test]
fn session_when_the_debugger_refuses_to_list_the_frames_should_stay_paused_and_take_a_step() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.refuse("stackTrace", "The call stack cannot be read now.");
    let debugging = DebuggingShell::with_debugger(fake_adapter).expect("the shell can be set up");
    let program = debugging.start_paused().expect("the program pauses");
    let is_asked = program.wait_for_request(is_for_frames).is_some();
    debugging.shell.settle();
    let after_the_refusal = debugging.session();

    // Act
    let outcome = debugging.shell.run(STEP_OVER);
    let has_stepped = debugging.wait_for_pause(2);

    // Assert
    assert!(is_asked, "the debugger was not asked for the frames of the pause: {program:?}");
    assert_eq!((after_the_refusal.get("state"), after_the_refusal.get("pauseCount")), (Some(&json!("paused")), Some(&json!(1))), "{after_the_refusal}");
    assert!(has_stepped, "the step did not end in a pause: {outcome:?}, {}", debugging.session());
}
