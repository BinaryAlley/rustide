//! Unit tests for [`AdapterResponse`].

use serde_json::json;

use crate::{AdapterBreakpointId, AdapterResponse, BreakpointStatus, CallFrame, CallFrameId, DebugAdapterError, DebuggedThread, DebuggedThreadId, SourceFile};

#[test]
fn decode_when_the_command_is_threads_should_return_the_threads() {
    // Arrange
    let body = json!({"threads": [{"id": 4242, "name": "Main Thread"}, {"id": 7, "name": ".NET Finalizer"}]});

    // Act
    let response = AdapterResponse::decode("threads", Some(body));

    // Assert
    let expected = vec![
        DebuggedThread { id: DebuggedThreadId::new(4242), name: "Main Thread".to_owned() },
        DebuggedThread { id: DebuggedThreadId::new(7), name: ".NET Finalizer".to_owned() },
    ];
    assert_eq!(response, Ok(AdapterResponse::Threads(expected)));
}

#[test]
fn decode_when_the_answer_holds_nothing_to_keep_should_return_done() {
    // Arrange
    let cases = [
        ("launch", Some(json!({}))),
        ("continue", Some(json!({"allThreadsContinued": true, "threadId": 7}))),
        ("initialize", Some(json!({"supportsConfigurationDoneRequest": true, "exceptionBreakpointFilters": [{"filter": "all", "label": "all"}]}))),
        ("disconnect", None),
    ];

    for (command, body) in cases {
        // Act
        let response = AdapterResponse::decode(command, body);

        // Assert
        assert_eq!(response, Ok(AdapterResponse::Done), "case: {command}");
    }
}

#[test]
fn decode_when_the_threads_are_not_as_the_protocol_gives_them_should_return_malformed_message() {
    // Arrange
    let cases = [
        ("no body", None),
        ("no list", Some(json!({}))),
        ("a list of numbers", Some(json!({"threads": [1, 2]}))),
        ("a thread without a name", Some(json!({"threads": [{"id": 1}]}))),
        ("a thread with an unknown field", Some(json!({"threads": [{"id": 1, "name": "a", "running": true}]}))),
        ("an unknown field beside the list", Some(json!({"threads": [], "more": 1}))),
    ];

    for (case, body) in cases {
        // Act
        let response = AdapterResponse::decode("threads", body);

        // Assert
        assert!(matches!(response, Err(DebugAdapterError::MalformedMessage { .. })), "case: {case}, unexpected response: {response:?}");
    }
}

/// The body is what netcoredbg 3.2.0 answered for a small program of our own that was paused in `Main`.
#[test]
fn decode_when_the_command_is_stack_trace_should_return_the_frames_and_how_many_there_are() {
    // Arrange
    let body = json!({
        "stackFrames": [
            {"column": 5, "endColumn": 6, "endLine": 32, "id": 0, "line": 32, "moduleId": "{6d1e0a52}", "name": "Shop.App.Program.Main()",
             "source": {"name": "Program.cs", "path": "C:\\shop\\Program.cs"}},
            {"column": 0, "endColumn": 0, "endLine": 0, "id": 1, "line": 0, "moduleId": "{6d1e0a52}", "name": "System.Environment.CallEntryPoint()"}
        ],
        "totalFrames": 7
    });

    // Act
    let response = AdapterResponse::decode("stackTrace", Some(body));

    // Assert
    let main = CallFrame {
        id: CallFrameId::new(0),
        name: "Shop.App.Program.Main()".to_owned(),
        source: Some(SourceFile { name: "Program.cs".to_owned(), path: "C:\\shop\\Program.cs".to_owned() }),
        line: 32,
        column: 5,
        end_line: 32,
        end_column: 6,
        module_id: "{6d1e0a52}".to_owned(),
    };
    let entry = CallFrame {
        id: CallFrameId::new(1),
        name: "System.Environment.CallEntryPoint()".to_owned(),
        source: None,
        line: 0,
        column: 0,
        end_line: 0,
        end_column: 0,
        module_id: "{6d1e0a52}".to_owned(),
    };
    assert_eq!(response, Ok(AdapterResponse::Frames { frames: vec![main, entry], total_count: Some(7) }));
}

#[test]
fn decode_when_the_stack_trace_does_not_say_how_many_frames_there_are_should_return_the_frames_without_a_count() {
    // Act
    let response = AdapterResponse::decode("stackTrace", Some(json!({"stackFrames": []})));

    // Assert
    assert_eq!(response, Ok(AdapterResponse::Frames { frames: Vec::new(), total_count: None }));
}

#[test]
fn decode_when_the_frames_are_not_as_the_protocol_gives_them_should_return_malformed_message() {
    // Arrange
    let cases = [
        ("no body", None),
        ("no list", Some(json!({"totalFrames": 0}))),
        ("a list of numbers", Some(json!({"stackFrames": [1, 2]}))),
        ("a frame without a name", Some(json!({"stackFrames": [{"column": 0, "endColumn": 0, "endLine": 0, "id": 1, "line": 0, "moduleId": ""}]}))),
        ("a count below zero", Some(json!({"stackFrames": [], "totalFrames": -1}))),
        ("an unknown field beside the list", Some(json!({"stackFrames": [], "more": 1}))),
    ];

    for (case, body) in cases {
        // Act
        let response = AdapterResponse::decode("stackTrace", body);

        // Assert
        assert!(matches!(response, Err(DebugAdapterError::MalformedMessage { .. })), "case: {case}, unexpected response: {response:?}");
    }
}

/// The body is what netcoredbg 3.2.0 answered before the program had started.
#[test]
fn decode_when_the_command_is_set_breakpoints_should_return_what_the_debugger_says_about_each() {
    // Arrange
    let pending = "The breakpoint is pending and will be resolved when debugging starts.";
    let body =
        json!({"breakpoints": [{"id": 1, "line": 37, "message": pending, "verified": false}, {"id": 2, "line": 28, "message": pending, "verified": false}]});

    // Act
    let response = AdapterResponse::decode("setBreakpoints", Some(body));
    let none = AdapterResponse::decode("setBreakpoints", Some(json!({"breakpoints": []})));

    // Assert
    let status = |id: i64, line: u32| BreakpointStatus {
        id: AdapterBreakpointId::new(id),
        line,
        is_bound: false,
        message: Some(pending.to_owned()),
        end_line: None,
        source: None,
    };
    assert_eq!(response, Ok(AdapterResponse::Breakpoints(vec![status(1, 37), status(2, 28)])));
    assert_eq!(none, Ok(AdapterResponse::Breakpoints(Vec::new())));
}

#[test]
fn decode_when_the_breakpoints_are_not_as_the_protocol_gives_them_should_return_malformed_message() {
    // Arrange
    let cases = [
        ("no body", None),
        ("no list", Some(json!({}))),
        ("a list of numbers", Some(json!({"breakpoints": [1, 2]}))),
        ("a breakpoint without a line", Some(json!({"breakpoints": [{"id": 1, "verified": true}]}))),
        ("an unknown field beside the list", Some(json!({"breakpoints": [], "more": 1}))),
    ];

    for (case, body) in cases {
        // Act
        let response = AdapterResponse::decode("setBreakpoints", body);

        // Assert
        assert!(matches!(response, Err(DebugAdapterError::MalformedMessage { .. })), "case: {case}, unexpected response: {response:?}");
    }
}
