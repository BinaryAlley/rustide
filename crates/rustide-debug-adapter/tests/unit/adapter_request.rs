//! Unit tests for [`AdapterRequest`].

use std::collections::BTreeMap;

use proptest::prelude::*;

use crate::{AdapterRequest, BreakpointLine, CallFrameId, DebuggedThreadId, ExceptionBreaks, ExceptionSelection, LaunchRequest, SourceFile, VariableSetId};

/// Returns a strategy for the requests that carry a thread or a number, each kind with generated values.
fn request_with_numbers() -> impl Strategy<Value = AdapterRequest> {
    (0..=7_usize, i64::MIN..=i64::MAX, 0..=u64::MAX, any::<bool>(), any::<(u32, u32)>()).prop_map(|(kind, thread, request_id, should_end_program, frames)| {
        let thread_id = DebuggedThreadId::new(thread);
        match kind {
            0 => AdapterRequest::Resume { thread_id },
            1 => AdapterRequest::Pause { thread_id },
            2 => AdapterRequest::StepOver { thread_id },
            3 => AdapterRequest::StepInto { thread_id },
            4 => AdapterRequest::StepOut { thread_id },
            5 => AdapterRequest::Disconnect { should_end_program },
            6 => AdapterRequest::StackTrace { thread_id, first_frame: frames.0, frame_limit: frames.1 },
            _ => AdapterRequest::Cancel { request_id },
        }
    })
}

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let thread_id = DebuggedThreadId::new(7);
    let source = SourceFile { name: "Program.cs".to_owned(), path: "C:\\shop\\Program.cs".to_owned() };
    let set = VariableSetId::from_reference(8).expect("a reference that is not zero names a set");
    let cases = [
        (
            AdapterRequest::initialize(),
            r#"{"command":"initialize","arguments":{"clientID":"rustide","adapterID":"coreclr","linesStartAt1":true,"columnsStartAt1":true,"pathFormat":"path"}}"#,
        ),
        (AdapterRequest::ConfigurationDone, r#"{"command":"configurationDone"}"#),
        (AdapterRequest::Threads, r#"{"command":"threads"}"#),
        (AdapterRequest::Resume { thread_id }, r#"{"command":"continue","arguments":{"threadId":7}}"#),
        (AdapterRequest::Pause { thread_id }, r#"{"command":"pause","arguments":{"threadId":7}}"#),
        (AdapterRequest::StepOver { thread_id }, r#"{"command":"next","arguments":{"threadId":7}}"#),
        (AdapterRequest::StepInto { thread_id }, r#"{"command":"stepIn","arguments":{"threadId":7}}"#),
        (AdapterRequest::StepOut { thread_id }, r#"{"command":"stepOut","arguments":{"threadId":7}}"#),
        (
            AdapterRequest::StackTrace { thread_id, first_frame: 0, frame_limit: 20 },
            r#"{"command":"stackTrace","arguments":{"threadId":7,"startFrame":0,"levels":20}}"#,
        ),
        (
            AdapterRequest::SetBreakpoints {
                source: source.clone(),
                breakpoints: vec![BreakpointLine { line: 37, condition: None }, BreakpointLine { line: 28, condition: None }],
            },
            r#"{"command":"setBreakpoints","arguments":{"source":{"name":"Program.cs","path":"C:\\shop\\Program.cs"},"breakpoints":[{"line":37},{"line":28}]}}"#,
        ),
        (
            AdapterRequest::SetBreakpoints { source, breakpoints: Vec::new() },
            r#"{"command":"setBreakpoints","arguments":{"source":{"name":"Program.cs","path":"C:\\shop\\Program.cs"},"breakpoints":[]}}"#,
        ),
        (AdapterRequest::ExceptionInfo { thread_id }, r#"{"command":"exceptionInfo","arguments":{"threadId":7}}"#),
        (AdapterRequest::Scopes { frame_id: CallFrameId::new(3) }, r#"{"command":"scopes","arguments":{"frameId":3}}"#),
        (AdapterRequest::Variables { set, first: 100, count: 50 }, r#"{"command":"variables","arguments":{"variablesReference":8,"start":100,"count":50}}"#),
        (
            AdapterRequest::Evaluate { expression: "cart.Count".to_owned(), frame_id: CallFrameId::new(3), context: "watch".to_owned() },
            r#"{"command":"evaluate","arguments":{"expression":"cart.Count","frameId":3,"context":"watch"}}"#,
        ),
        (
            AdapterRequest::SetExpression { expression: "cart.Count".to_owned(), value: "count + 1".to_owned(), frame_id: CallFrameId::new(3) },
            r#"{"command":"setExpression","arguments":{"expression":"cart.Count","value":"count + 1","frameId":3}}"#,
        ),
        (AdapterRequest::Disconnect { should_end_program: true }, r#"{"command":"disconnect","arguments":{"terminateDebuggee":true}}"#),
        (AdapterRequest::Cancel { request_id: 12 }, r#"{"command":"cancel","arguments":{"requestId":12}}"#),
    ];

    for (request, expected) in cases {
        // Act
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Assert
        assert_eq!(json, expected);
    }
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<AdapterRequest>(r#"{"command":"pause","arguments":{"threadId":7,"extra":true}}"#);

    // Assert
    let error = result.expect_err("a request with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

#[test]
fn command_when_called_should_return_the_name_that_is_written() {
    // Arrange
    let thread_id = DebuggedThreadId::new(1);
    let launch = LaunchRequest {
        program: "Shop.App.dll".to_owned(),
        arguments: Vec::new(),
        working_directory: String::new(),
        environment: BTreeMap::new(),
        should_stop_at_entry: false,
        is_limited_to_user_code: true,
        should_step_over_properties: true,
    };
    let requests = [
        AdapterRequest::initialize(),
        AdapterRequest::Launch(launch),
        AdapterRequest::ConfigurationDone,
        AdapterRequest::Threads,
        AdapterRequest::Resume { thread_id },
        AdapterRequest::Pause { thread_id },
        AdapterRequest::StepOver { thread_id },
        AdapterRequest::StepInto { thread_id },
        AdapterRequest::StepOut { thread_id },
        AdapterRequest::StackTrace { thread_id, first_frame: 0, frame_limit: 1 },
        AdapterRequest::SetBreakpoints { source: SourceFile { name: "a.cs".to_owned(), path: "a.cs".to_owned() }, breakpoints: Vec::new() },
        AdapterRequest::set_exception_breakpoints(&ExceptionBreaks::default()),
        AdapterRequest::Scopes { frame_id: CallFrameId::new(0) },
        AdapterRequest::ExceptionInfo { thread_id },
        AdapterRequest::Variables { set: VariableSetId::from_reference(1).expect("a reference that is not zero names a set"), first: 0, count: 0 },
        AdapterRequest::evaluate("cart.Count".to_owned(), CallFrameId::new(0)),
        AdapterRequest::SetExpression { expression: "count".to_owned(), value: "1".to_owned(), frame_id: CallFrameId::new(0) },
        AdapterRequest::Disconnect { should_end_program: false },
        AdapterRequest::Cancel { request_id: 1 },
    ];

    for request in requests {
        // Act
        let command = request.command();

        // Assert
        let written = serde_json::to_value(&request).expect("a request always serializes");
        assert_eq!(written.get("command").and_then(|name| name.as_str()), Some(command), "request: {request:?}");
    }
}

/// Covers DEBUGRUN-065 and DEBUGRUN-067: the debugger is told all types, only some, or all but some, each for the two occasions at which it can pause, and
/// nothing for an occasion at which it is to pause at no type.
#[test]
fn set_exception_breakpoints_when_called_should_name_the_types_as_the_debugger_reads_them() {
    // Arrange
    let types = || vec!["System.FormatException".to_owned(), "Shop.App.CartException".to_owned()];
    let cases = [
        (ExceptionSelection::None, ExceptionSelection::None, "[]"),
        (ExceptionSelection::All, ExceptionSelection::None, r#"[{"filterId":"all"}]"#),
        (ExceptionSelection::None, ExceptionSelection::All, r#"[{"filterId":"user-unhandled"}]"#),
        (
            ExceptionSelection::Only(types()),
            ExceptionSelection::AllBut(types()),
            r#"[{"filterId":"all","condition":"System.FormatException Shop.App.CartException"},{"filterId":"user-unhandled","condition":"!System.FormatException Shop.App.CartException"}]"#,
        ),
        // A condition without a type means every type to the debugger.
        (ExceptionSelection::Only(Vec::new()), ExceptionSelection::AllBut(Vec::new()), r#"[{"filterId":"user-unhandled"}]"#),
    ];

    for (thrown, unhandled_by_user, expected) in cases {
        // Act
        let request = AdapterRequest::set_exception_breakpoints(&ExceptionBreaks { thrown, unhandled_by_user });

        // Assert
        let json = serde_json::to_string(&request).expect("a request always serializes");
        assert_eq!(json, format!(r#"{{"command":"setExceptionBreakpoints","arguments":{{"filters":[],"filterOptions":{expected}}}}}"#));
    }
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(request in request_with_numbers()) {
        // Arrange
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: AdapterRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
