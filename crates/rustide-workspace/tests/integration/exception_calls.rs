//! Integration tests for the calls that a session knows at an exception for which the debugger lists calls out of the text of the exception
//! (specs/debugger/running-and-stepping.md, DEBUGRUN-129).

use std::collections::BTreeMap;

use rustide_debug_adapter::{
    AdapterRequest, LaunchRequest,
    fixtures::{FakeDebugAdapter, FakeDebuggedProgram},
};
use rustide_workspace::{DebugSession, DebugSessionState, PausedFrames};
use serde_json::{Value, json};

use crate::debug_session::DrivenSession;

/// The calls that a session knows, each as its identifier and its name, with how many there are.
type KnownCalls = (Vec<(i64, String)>, Option<u64>);

/// Returns the call `id` of a method called `name`, as the debugger lists one of the stopped program: at `line` of a file, or without a source for zero.
fn call(id: usize, name: &str, line: u32) -> Value {
    let (column, source) = if line > 0 { (9, json!({"name": "Cart.cs", "path": "shop/Cart.cs"})) } else { (0, Value::Null) };
    json!({"id": id, "name": name, "line": line, "column": column, "endLine": line, "endColumn": column, "moduleId": "shop", "source": source})
}

/// Returns the call `id` of a method called `name` at `line`, as the debugger reads one out of the text of an exception.
fn call_from_text(id: usize, name: &str, line: u32) -> Value {
    let source = json!({"name": "Cart.cs", "path": "shop/Cart.cs"});
    json!({"id": id, "name": name, "line": line, "column": 0, "endLine": line, "endColumn": 0, "moduleId": "", "source": source})
}

/// Returns `names` as the calls of a stopped program, the newest first, each with its line.
fn calls(names: &[(&str, u32)]) -> Vec<Value> {
    names.iter().enumerate().map(|(id, (name, line))| call(id, name, *line)).collect()
}

/// Returns `names` as calls that were read out of a text, the newest first, each with its line.
fn calls_from_text(names: &[(&str, u32)]) -> Vec<Value> {
    names.iter().enumerate().map(|(id, (name, line))| call_from_text(id, name, *line)).collect()
}

/// Lets a program with the calls `stopped` pause for `reason` with a debugger that reads `read` out of the text of an exception. Returns the session and the
/// program once the session knows the calls.
///
/// # Errors
///
/// Returns what did not happen.
fn paused(reason: &str, stopped: Vec<Value>, read: Vec<Value>) -> Result<(DrivenSession, FakeDebuggedProgram), String> {
    let fake_adapter = FakeDebugAdapter::answering();
    fake_adapter.set_frames(stopped);
    fake_adapter.set_frames_from_text(read);
    let client = fake_adapter.client();
    let program = fake_adapter.next_program().ok_or("the client did not start its debugger")?;
    let launch = LaunchRequest {
        program: "Shop.App.dll".to_owned(),
        arguments: Vec::new(),
        working_directory: "shop".to_owned(),
        environment: BTreeMap::new(),
        should_stop_at_entry: false,
        is_limited_to_user_code: true,
        should_step_over_properties: true,
    };
    let mut driven = DrivenSession::start(fake_adapter, client, launch);
    let is_running = driven.drive_until(|session| session.state() == &DebugSessionState::Running);
    program.pause(reason);
    let is_known = driven.drive_until(|session| session.frames() != &PausedFrames::Unknown);
    if is_running && is_known { Ok((driven, program)) } else { Err(format!("the program did not pause: {:?}", driven.session.state())) }
}

/// Returns the calls that `session` knows; `None` when it knows none.
fn known_calls(session: &DebugSession) -> Option<KnownCalls> {
    let PausedFrames::Listed { frames, total_count } = session.frames() else { return None };
    Some((frames.iter().map(|frame| (frame.id.get(), frame.name.clone())).collect(), *total_count))
}

/// Returns `calls` as [`known_calls`] does, of `total` calls.
fn known(calls: &[(i64, &str)], total: u64) -> KnownCalls {
    (calls.iter().map(|(id, name)| (*id, (*name).to_owned())).collect(), Some(total))
}

/// Returns the parts of the call stack that the debugger of `program` was asked for, each as its first call and how many calls it has at most.
fn asked_parts(program: &FakeDebuggedProgram) -> Vec<(u32, u32)> {
    let part_of = |request: AdapterRequest| {
        if let AdapterRequest::StackTrace { first_frame, frame_limit, .. } = request { Some((first_frame, frame_limit)) } else { None }
    };
    program.requests().into_iter().filter_map(part_of).collect()
}

/// Covers DEBUGRUN-129: in place of the calls out of the text the session knows those of the stopped program, without the ones with which the runtime throws.
/// Whatever else was passed over is external code.
#[test]
fn session_when_the_calls_come_from_the_text_of_an_exception_should_know_those_of_the_stopped_program() {
    // Arrange
    let one_call = (
        "the only call with a source throws",
        calls(&[("[internal]", 0), ("System.Runtime.EH.RhThrowEx()", 0), ("Main()", 3), ("Entry()", 0)]),
        calls_from_text(&[("Main(String[] args)", 3)]),
        known(&[(2, "Main()"), (3, "Entry()")], 2),
        2,
    );
    let several_calls = (
        "a call throws that another one made",
        calls(&[("[internal]", 0), ("System.Runtime.EH.RhThrowEx()", 0), ("Total()", 7), ("Main()", 3), ("Entry()", 0)]),
        calls_from_text(&[("Total(Int32 price)", 7), ("Main()", 3)]),
        known(&[(2, "Total()"), (3, "Main()"), (4, "Entry()")], 3),
        3,
    );
    let framework = (
        "the framework throws below several calls",
        calls(&[("[internal]", 0), ("System.Runtime.EH.RhThrowEx()", 0), ("Fail()", 0), ("Parse()", 0), ("Total()", 7), ("Apply()", 5), ("Main()", 3)]),
        calls_from_text(&[("Total(Int32 price)", 7), ("Apply()", 5), ("Main()", 3)]),
        known(&[(2, "[External Code]"), (3, "Parse()"), (4, "Total()"), (5, "Apply()"), (6, "Main()")], 5),
        4,
    );

    for (case, stopped, read, expected, request_count) in [one_call, several_calls, framework] {
        // Act
        let (driven, program) = paused("exception", stopped, read).expect("the program pauses");

        // Assert
        assert_eq!(known_calls(&driven.session), Some(expected), "{case}");
        let expected_parts: Vec<(u32, u32)> = (0..request_count).map(|first| (first, 1_000 - first)).collect();
        assert_eq!(asked_parts(&program), expected_parts, "{case}");
    }
}

/// Covers DEBUGRUN-129: calls of the stopped program are asked for once, also at an exception, and so is every call stack at another pause.
#[test]
fn session_when_the_calls_are_those_of_the_stopped_program_should_ask_for_them_once() {
    // Arrange
    let from_the_framework = calls(&[("Fail()", 0), ("Main()", 3)]);
    let from_the_program = calls(&[("Main()", 3), ("Entry()", 0)]);
    let read = calls_from_text(&[("Main()", 3)]);
    let cases = [
        ("exception", from_the_program, read.clone(), known(&[(0, "Main()"), (1, "Entry()")], 2)),
        ("exception", from_the_framework.clone(), Vec::new(), known(&[(0, "Fail()"), (1, "Main()")], 2)),
        ("pause", from_the_framework, read, known(&[(0, "Main()")], 1)),
    ];

    for (reason, stopped, read_calls, expected) in cases {
        // Act
        let (driven, program) = paused(reason, stopped, read_calls).expect("the program pauses");

        // Assert
        assert_eq!((known_calls(&driven.session), asked_parts(&program)), (Some(expected), vec![(0, 1_000)]), "{reason}");
    }
}

/// Covers DEBUGRUN-129 and DEBUGRUN-056: of a very deep call stack no call beyond the newest 1,000 is asked for, and the calls that are left out do not count.
#[test]
fn session_when_the_stopped_program_has_very_many_calls_should_ask_for_the_newest_1000_and_know_how_many_there_are() {
    // Arrange
    let leading = [call(0, "[internal]", 0), call(1, "System.Runtime.EH.RhThrowEx()", 0)];
    let stopped = leading.into_iter().chain((2..5_000).map(|id| call(id, "Descend()", 7))).collect();

    // Act
    let (driven, program) = paused("exception", stopped, calls_from_text(&[("Descend(Int32 depth)", 7)])).expect("the program pauses");

    // Assert
    let (listed, total) = known_calls(&driven.session).expect("the calls are known");
    assert_eq!((listed.len(), listed.last().map(|(id, _)| *id), total), (998, Some(999), Some(4_998)));
    assert_eq!(asked_parts(&program), [(0, 1_000), (1, 999)]);
}

/// Covers DEBUGRUN-129: the calls of the first answer stay when no call of the stopped program has a source, and the debugger is not asked without end.
#[test]
fn session_when_no_call_with_a_source_is_found_should_keep_the_calls_of_the_text() {
    // Arrange
    let without_source = |count: usize| (0..count).map(|id| call(id, "Run()", 0)).collect::<Vec<Value>>();
    let read = |count: usize| (0..count).map(|id| call_from_text(id, "Await()", 7)).collect::<Vec<Value>>();
    let cases = [("fewer calls than in the text", 3, 5, 6), ("more calls than in the text", 9, 2, 3), ("very many of both", 200, 100, 33)];

    for (case, stopped_count, read_count, request_count) in cases {
        // Act
        let (driven, program) = paused("exception", without_source(stopped_count), read(read_count)).expect("the program pauses");

        // Assert
        let (listed, total) = known_calls(&driven.session).expect("the calls are known");
        let is_from_text = listed.iter().all(|(_, name)| name == "Await()");
        assert_eq!((is_from_text, listed.len(), total), (true, read_count, u64::try_from(read_count).ok()), "{case}");
        assert!(asked_parts(&program).len() <= request_count, "{case}: {:?}", asked_parts(&program));
    }
}
