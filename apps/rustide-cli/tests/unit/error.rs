//! Unit tests for [`JsonRpcError`] and [`McpServerError`].

use std::io;

use serde_json::json;

use crate::error::{JsonRpcError, McpServerError};

#[test]
fn code_when_called_should_return_the_json_rpc_code_of_each_kind() {
    // Arrange
    let cases = [
        ("parse error", JsonRpcError::ParseError { reason: "bad".to_owned() }, -32_700),
        ("invalid request", JsonRpcError::InvalidRequest { reason: "bad".to_owned() }, -32_600),
        ("method not found", JsonRpcError::MethodNotFound { method: "unknown".to_owned() }, -32_601),
        ("invalid params", JsonRpcError::InvalidParams { reason: "bad".to_owned() }, -32_602),
        ("internal error", JsonRpcError::InternalError { reason: "bad".to_owned() }, -32_603),
    ];

    for (case, error, expected) in cases {
        // Act
        let code = error.code();

        // Assert
        assert_eq!(code, expected, "case: {case}");
    }
}

#[test]
fn to_json_when_called_should_hold_the_code_and_the_message() {
    // Arrange
    let error = JsonRpcError::MethodNotFound { method: "resources/list".to_owned() };

    // Act
    let json = error.to_json();

    // Assert
    assert_eq!(json, json!({ "code": -32_601, "message": error.to_string() }));
    assert!(error.to_string().contains("resources/list"), "unexpected message: {error}");
}

#[test]
fn to_string_when_writing_failed_should_include_the_cause() {
    // Arrange
    let error = McpServerError::WriteFailed { source: io::Error::new(io::ErrorKind::BrokenPipe, "pipe closed") };

    // Act
    let message = error.to_string();

    // Assert
    assert!(message.contains("pipe closed"), "unexpected message: {message}");
}
