//! Unit tests for the wire format of [`AutomationRequest`].

use std::collections::BTreeMap;

use crate::AutomationRequest;

#[test]
fn serialize_when_called_should_write_the_documented_wire_format() {
    // Arrange
    let cases = [
        (AutomationRequest::ListCommands, r#"{"type":"listCommands"}"#),
        (AutomationRequest::ListStates, r#"{"type":"listStates"}"#),
        (AutomationRequest::ReadState { state: "shell.status-bar".to_owned() }, r#"{"type":"readState","body":{"state":"shell.status-bar"}}"#),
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
    ];

    for text in cases {
        // Act
        let request = serde_json::from_str::<AutomationRequest>(text);

        // Assert
        assert!(request.is_err(), "case: {text}");
    }
}
