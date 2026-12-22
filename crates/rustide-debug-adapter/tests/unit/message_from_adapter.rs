//! Unit tests for [`MessageFromAdapter`].

use serde_json::json;

use crate::MessageFromAdapter;

#[test]
fn deserialize_when_json_is_the_wire_format_should_return_the_message() {
    // Arrange
    let cases = [
        (
            r#"{"body":{"threads":[]},"command":"threads","request_seq":3,"seq":9,"success":true,"type":"response"}"#,
            MessageFromAdapter::Response {
                seq: 9,
                request_seq: 3,
                success: true,
                command: "threads".to_owned(),
                message: None,
                body: Some(json!({"threads": []})),
            },
        ),
        (
            r#"{"command":"launch","message":"Failed command 'launch' : 0x80070002","request_seq":2,"seq":5,"success":false,"type":"response"}"#,
            MessageFromAdapter::Response {
                seq: 5,
                request_seq: 2,
                success: false,
                command: "launch".to_owned(),
                message: Some("Failed command 'launch' : 0x80070002".to_owned()),
                body: None,
            },
        ),
        (
            r#"{"body":{"exitCode":3},"event":"exited","seq":12,"type":"event"}"#,
            MessageFromAdapter::Event { seq: 12, event: "exited".to_owned(), body: Some(json!({"exitCode": 3})) },
        ),
        (
            r#"{"arguments":{"kind":"external"},"command":"runInTerminal","seq":4,"type":"request"}"#,
            MessageFromAdapter::Request { seq: 4, command: "runInTerminal".to_owned(), arguments: Some(json!({"kind": "external"})) },
        ),
    ];

    for (json, expected) in cases {
        // Act
        let message = serde_json::from_str::<MessageFromAdapter>(json);

        // Assert
        assert_eq!(message.ok(), Some(expected), "case: {json}");
    }
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<MessageFromAdapter>(r#"{"event":"exited","seq":12,"type":"event","extra":true}"#);

    // Assert
    let error = result.expect_err("a message with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}
