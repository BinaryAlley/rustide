//! Unit tests for the wire format of [`ConnectRequest`] and [`ConnectResponse`].

use std::path::PathBuf;

use crate::connect_message::{ConnectRequest, ConnectResponse};

/// Covers MCPOPTIONS-059: the messages that say which folders an agent was given.
#[test]
fn serialize_when_called_should_write_the_documented_wire_format() {
    // Arrange
    let cases = [
        (vec![], r#"{"type":"connect","body":{"folders":[]}}"#),
        (vec![PathBuf::from("/work/shared"), PathBuf::from("/more")], r#"{"type":"connect","body":{"folders":["/work/shared","/more"]}}"#),
    ];

    for (folders, expected) in cases {
        let request = ConnectRequest::Connect { folders };

        // Act
        let text = serde_json::to_string(&request).expect("the message can be written");

        // Assert
        assert_eq!(text, expected);
        assert_eq!(serde_json::from_str::<ConnectRequest>(&text).ok(), Some(request));
    }
    let answer = serde_json::to_string(&ConnectResponse::Connected).expect("the message can be written");
    assert_eq!(answer, r#"{"type":"connected"}"#);
    assert_eq!(serde_json::from_str::<ConnectResponse>(&answer).ok(), Some(ConnectResponse::Connected));
}

#[test]
fn deserialize_when_the_message_is_hostile_should_fail() {
    // Arrange
    let cases = [
        "",
        "{}",
        r#"{"type":"connect"}"#,
        r#"{"type":"connect","body":{}}"#,
        r#"{"type":"connect","body":{"folders":null}}"#,
        r#"{"type":"connect","body":{"folders":"/work"}}"#,
        r#"{"type":"connect","body":{"folders":[1]}}"#,
        r#"{"type":"connect","body":{"folders":[],"all":true}}"#,
        r#"{"type":"connect","body":{"folders":[]},"more":1}"#,
        r#"{"type":"connect","body":{"folders":[],"folders":["/"]}}"#,
    ];

    for text in cases {
        // Act
        let request = serde_json::from_str::<ConnectRequest>(text);

        // Assert
        assert!(request.is_err(), "case: {text}");
    }
}
