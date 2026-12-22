//! Unit tests for [`AdapterResponse`].

use serde_json::json;

use crate::{AdapterResponse, DebugAdapterError, DebuggedThread, DebuggedThreadId};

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
