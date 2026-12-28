//! Unit tests for [`AdapterResponse`].

use serde_json::json;

use crate::{
    AdapterBreakpointId, AdapterResponse, BreakpointStatus, CallFrame, CallFrameId, DebugAdapterError, DebuggedThread, DebuggedThreadId, DebuggedVariable,
    EvaluatedValue, ExceptionBreakMode, ExceptionDetails, SourceFile, ThrownException, VariableScope, VariableSetId,
};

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

/// The bodies are what netcoredbg 3.2.0 answered for a small program of our own that was paused in `Main`.
#[test]
fn decode_when_the_command_is_scopes_or_variables_should_return_them_with_the_sets_that_hold_more() {
    // Arrange
    let scopes = json!({"scopes": [
        {"expensive": false, "name": "Locals", "namedVariables": 5, "variablesReference": 1},
        {"expensive": false, "name": "Statics", "variablesReference": 0}
    ]});
    let variables = json!({"variables": [
        {"evaluateName": "arguments", "name": "arguments", "namedVariables": 1, "type": "string[]", "value": "{string[1]}", "variablesReference": 2},
        {"evaluateName": "discount", "name": "discount", "type": "int", "value": "0", "variablesReference": 0}
    ]});

    // Act
    let decoded_scopes = AdapterResponse::decode("scopes", Some(scopes));
    let decoded_variables = AdapterResponse::decode("variables", Some(variables));

    // Assert
    let expected_scopes = vec![
        VariableScope { name: "Locals".to_owned(), variables: VariableSetId::from_reference(1), named_count: Some(5) },
        VariableScope { name: "Statics".to_owned(), variables: None, named_count: None },
    ];
    let expected_variables = vec![
        DebuggedVariable {
            name: "arguments".to_owned(),
            value: "{string[1]}".to_owned(),
            type_name: "string[]".to_owned(),
            evaluate_name: "arguments".to_owned(),
            members: VariableSetId::from_reference(2),
            named_count: Some(1),
        },
        DebuggedVariable {
            name: "discount".to_owned(),
            value: "0".to_owned(),
            type_name: "int".to_owned(),
            evaluate_name: "discount".to_owned(),
            members: None,
            named_count: None,
        },
    ];
    assert_eq!(decoded_scopes, Ok(AdapterResponse::Scopes(expected_scopes)));
    assert_eq!(decoded_variables, Ok(AdapterResponse::Variables(expected_variables)));
}

#[test]
fn decode_when_scopes_or_variables_are_not_as_the_protocol_gives_them_should_return_malformed_message() {
    // Arrange
    let cases = [
        ("scopes", None),
        ("scopes", Some(json!({"scopes": [{"name": "Locals"}]}))),
        ("scopes", Some(json!({"scopes": [{"expensive": false, "name": "Locals", "variablesReference": -1}]}))),
        ("scopes", Some(json!({"scopes": [{"expensive": false, "name": "Locals", "variablesReference": 1, "line": 3}]}))),
        ("variables", Some(json!({}))),
        ("variables", Some(json!({"variables": [{"name": "a", "value": "1", "type": "int", "evaluateName": "a"}]}))),
        ("variables", Some(json!({"variables": [{"name": "a", "value": 1, "type": "int", "evaluateName": "a", "variablesReference": 0}]}))),
        (
            "variables",
            Some(json!({"variables": [{"name": "a", "value": "1", "type": "int", "evaluateName": "a", "variablesReference": 0, "memoryReference": "0x1"}]})),
        ),
    ];

    for (command, body) in cases {
        // Act
        let response = AdapterResponse::decode(command, body.clone());

        // Assert
        assert!(matches!(response, Err(DebugAdapterError::MalformedMessage { .. })), "case: {command} {body:?}, unexpected response: {response:?}");
    }
}

/// Covers BREAKPOINT-083 and IMMEDIATE-005: the value comes with the set that holds its members. The bodies are what the pinned debugger answered for a small
/// program of our own.
#[test]
fn decode_when_the_command_is_evaluate_should_return_the_value_with_the_set_of_its_members() {
    // Arrange
    let number = json!({"result": "3", "type": "int", "variablesReference": 0});
    let item = json!({"result": "{Shop.App.Item}", "type": "Shop.App.Item", "variablesReference": 4, "namedVariables": 2});

    // Act
    let decoded = [number, item].map(|body| AdapterResponse::decode("evaluate", Some(body)));

    // Assert
    let expected_number = EvaluatedValue { text: "3".to_owned(), type_name: Some("int".to_owned()), members: None, named_count: None };
    let expected_item = EvaluatedValue {
        text: "{Shop.App.Item}".to_owned(),
        type_name: Some("Shop.App.Item".to_owned()),
        members: VariableSetId::from_reference(4),
        named_count: Some(2),
    };
    assert_eq!(decoded, [Ok(AdapterResponse::Value(expected_number)), Ok(AdapterResponse::Value(expected_item))]);
}

#[test]
fn decode_when_the_value_is_not_as_the_protocol_gives_it_should_return_malformed_message() {
    // Arrange
    let cases = [
        ("no body", None),
        ("no value", Some(json!({"type": "int", "variablesReference": 0}))),
        ("a value that is no text", Some(json!({"result": 3, "type": "int", "variablesReference": 0}))),
        ("a set below zero", Some(json!({"result": "3", "type": "int", "variablesReference": -1}))),
        ("an unknown field", Some(json!({"result": "3", "type": "int", "variablesReference": 0, "more": 1}))),
    ];

    for (case, body) in cases {
        // Act
        let response = AdapterResponse::decode("evaluate", body);

        // Assert
        assert!(matches!(response, Err(DebugAdapterError::MalformedMessage { .. })), "case: {case}, unexpected response: {response:?}");
    }
}

/// Covers EXPREAD-013: what the debugger answers to a setting is never shown, because it can be the old value, so nothing of it is kept.
#[test]
fn decode_when_the_command_is_set_expression_should_keep_nothing_of_the_answer() {
    // Arrange
    let body = json!({"value": "4"});

    // Act
    let response = AdapterResponse::decode("setExpression", Some(body));

    // Assert
    assert_eq!(response, Ok(AdapterResponse::Done));
}

/// The body is what netcoredbg 3.2.0 answered for a small program of our own that had thrown an exception which nothing handled.
#[test]
fn decode_when_the_command_is_exception_info_should_return_the_exception() {
    // Arrange
    let body = json!({
        "breakMode": "unhandled",
        "description": "An unhandled exception of type 'System.NullReferenceException' occurred in Shop.App.dll: 'Object reference not set to an instance of an object.'",
        "details": {
            "evaluateName": "$exception",
            "formattedDescription": "**System.NullReferenceException** 'Object reference not set to an instance of an object.'",
            "fullTypeName": "System.NullReferenceException",
            "message": "Object reference not set to an instance of an object.",
            "source": "Shop.App",
            "stackTrace": "   at Shop.App.Program.Main(String[] arguments) in C:\\shop\\Program.cs:line 42",
            "typeName": "NullReferenceException"
        },
        "exceptionId": "CLR/System.NullReferenceException"
    });

    // Act
    let response = AdapterResponse::decode("exceptionInfo", Some(body));
    let malformed = AdapterResponse::decode("exceptionInfo", Some(json!({"exceptionId": "CLR/System.NullReferenceException"})));

    // Assert
    let expected = ThrownException {
        id: "CLR/System.NullReferenceException".to_owned(),
        description:
            "An unhandled exception of type 'System.NullReferenceException' occurred in Shop.App.dll: 'Object reference not set to an instance of an object.'"
                .to_owned(),
        break_mode: ExceptionBreakMode::Unhandled,
        details: ExceptionDetails {
            type_name: "NullReferenceException".to_owned(),
            full_type_name: "System.NullReferenceException".to_owned(),
            message: Some("Object reference not set to an instance of an object.".to_owned()),
            stack_trace: "   at Shop.App.Program.Main(String[] arguments) in C:\\shop\\Program.cs:line 42".to_owned(),
            source: "Shop.App".to_owned(),
            formatted_description: "**System.NullReferenceException** 'Object reference not set to an instance of an object.'".to_owned(),
            evaluate_name: "$exception".to_owned(),
            inner: Vec::new(),
        },
    };
    assert_eq!(response, Ok(AdapterResponse::Exception(Box::new(expected))));
    assert!(matches!(malformed, Err(DebugAdapterError::MalformedMessage { .. })), "unexpected response: {malformed:?}");
}
