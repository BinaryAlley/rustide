//! Unit tests for the wire format of [`AutomationRequest`].

use std::collections::BTreeMap;

use crate::AutomationRequest;

#[test]
fn serialize_when_called_should_write_the_documented_wire_format() {
    // Arrange
    let cases = [
        (AutomationRequest::ListCommands, r#"{"type":"listCommands"}"#),
        (AutomationRequest::ListStates, r#"{"type":"listStates"}"#),
        (
            AutomationRequest::ReadState { state: "shell.status-bar".to_owned(), start: None, count: None },
            r#"{"type":"readState","body":{"state":"shell.status-bar"}}"#,
        ),
        (
            AutomationRequest::RunCommand {
                command: "file.open-project-solution".to_owned(),
                arguments: BTreeMap::from([("path".to_owned(), "C:/a.sln".to_owned())]),
            },
            r#"{"type":"runCommand","body":{"command":"file.open-project-solution","arguments":{"path":"C:/a.sln"}}}"#,
        ),
    ];

    for (request, expected) in cases {
        // Act
        let text = serde_json::to_string(&request).expect("requests can be written");

        // Assert
        assert_eq!(text, expected);
        assert_eq!(serde_json::from_str::<AutomationRequest>(&text).ok(), Some(request));
    }
}

#[test]
fn deserialize_when_arguments_are_left_out_should_take_none() {
    // Act
    let request: Result<AutomationRequest, _> = serde_json::from_str(r#"{"type":"runCommand","body":{"command":"file.exit"}}"#);

    // Assert
    assert_eq!(request.ok(), Some(AutomationRequest::RunCommand { command: "file.exit".to_owned(), arguments: BTreeMap::new() }));
}

#[test]
fn deserialize_when_message_is_hostile_should_fail() {
    // Arrange
    let cases = [
        "",
        "{}",
        r#"{"type":"deleteEverything"}"#,
        r#"{"type":"readState","body":{"state":"a","extra":1}}"#,
        r#"{"type":"readState","body":{"state":null}}"#,
        r#"{"type":"runCommand","body":{"command":"x","arguments":{"path":1}}}"#,
        r#"{"type":"readState","body":{"state":"a"},"more":true}"#,
        r#"{"type":"readState","body":{"start":1,"count":2}}"#,
        r#"{"type":"readState","body":{"state":"a","start":1,"count":2,"end":3}}"#,
        r#"{"type":"readState","body":{"state":"a","start":-1}}"#,
        r#"{"type":"readState","body":{"state":"a","count":1.5}}"#,
        r#"{"type":"readState","body":{"state":"a","count":"2"}}"#,
        r#"{"type":"readState","body":{"state":"a","start":1,"start":2}}"#,
        r#"{"type":"listStates","body":{"start":1}}"#,
    ];

    for text in cases {
        // Act
        let request = serde_json::from_str::<AutomationRequest>(text);

        // Assert
        assert!(request.is_err(), "case: {text}");
    }
}

/// Covers LONGSTATE-010: what is left out of a read is left out of its message, so that a read without a part looks as it always did.
#[test]
fn serialize_when_a_read_names_a_part_should_write_only_what_it_names() {
    // Arrange
    let cases = [
        (Some(400), Some(50), r#"{"type":"readState","body":{"state":"a","start":400,"count":50}}"#),
        (Some(400), None, r#"{"type":"readState","body":{"state":"a","start":400}}"#),
        (None, Some(0), r#"{"type":"readState","body":{"state":"a","count":0}}"#),
        (Some(0), None, r#"{"type":"readState","body":{"state":"a","start":0}}"#),
        (None, None, r#"{"type":"readState","body":{"state":"a"}}"#),
        (Some(usize::MAX), Some(usize::MAX), r#"{"type":"readState","body":{"state":"a","start":18446744073709551615,"count":18446744073709551615}}"#),
    ];

    for (start, count, expected) in cases {
        let request = AutomationRequest::ReadState { state: "a".to_owned(), start, count };

        // Act
        let text = serde_json::to_string(&request).expect("requests can be written");

        // Assert
        assert_eq!(text, expected);
        assert_eq!(serde_json::from_str::<AutomationRequest>(&text).ok(), Some(request));
    }
}
