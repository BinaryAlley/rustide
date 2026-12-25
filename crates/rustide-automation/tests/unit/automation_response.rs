//! Unit tests for the wire format of [`AutomationResponse`].

use crate::{
    AgentAccessDescription, AutomationResponse, CommandDescription, ParameterDescription, ParameterType, PermissionDescription, RunOutcome, StateDescription,
};

#[test]
fn serialize_when_called_should_write_the_documented_wire_format() {
    // Arrange
    let cases = [
        (
            AutomationResponse::CommandRun { outcome: RunOutcome::Completed { status_message: "Ready".to_owned() } },
            r#"{"type":"commandRun","body":{"outcome":{"kind":"completed","statusMessage":"Ready"}}}"#,
        ),
        (
            AutomationResponse::CommandRun { outcome: RunOutcome::Asked { question: 7, message: "m".to_owned() } },
            r#"{"type":"commandRun","body":{"outcome":{"kind":"asked","question":7,"message":"m"}}}"#,
        ),
        (AutomationResponse::CommandRun { outcome: RunOutcome::UnknownCommand }, r#"{"type":"commandRun","body":{"outcome":{"kind":"unknownCommand"}}}"#),
        (
            AutomationResponse::CommandRun { outcome: RunOutcome::NotImplemented { message: "m".to_owned() } },
            r#"{"type":"commandRun","body":{"outcome":{"kind":"notImplemented","message":"m"}}}"#,
        ),
        (AutomationResponse::Error { message: "refused".to_owned() }, r#"{"type":"error","body":{"message":"refused"}}"#),
        (
            AutomationResponse::States { states: vec![StateDescription { id: "shell.status-bar".to_owned(), description: "d".to_owned(), is_long: false }] },
            r#"{"type":"states","body":{"states":[{"id":"shell.status-bar","description":"d","isLong":false}]}}"#,
        ),
        (
            AutomationResponse::States {
                states: vec![StateDescription { id: "solution-explorer.tree".to_owned(), description: "d".to_owned(), is_long: true }],
            },
            r#"{"type":"states","body":{"states":[{"id":"solution-explorer.tree","description":"d","isLong":true}]}}"#,
        ),
        (
            AutomationResponse::State { state: "s".to_owned(), value: serde_json::json!({"text": "Ready"}) },
            r#"{"type":"state","body":{"state":"s","value":{"text":"Ready"}}}"#,
        ),
        (
            AutomationResponse::Commands {
                commands: vec![CommandDescription {
                    id: "file.open-project-solution".to_owned(),
                    label: "Project/Solution...".to_owned(),
                    shortcut: Some("Ctrl+Shift+O".to_owned()),
                    is_implemented: true,
                    parameters: vec![ParameterDescription {
                        name: "path".to_owned(),
                        description: "d".to_owned(),
                        parameter_type: ParameterType::Path,
                        is_required: false,
                    }],
                    agent_access: AgentAccessDescription::NeedsPermissions {
                        permissions: vec![PermissionDescription {
                            name: "Run Programs".to_owned(),
                            description: "d".to_owned(),
                            is_on: false,
                            for_argument: None,
                        }],
                    },
                    result_note: None,
                }],
            },
            r#"{"type":"commands","body":{"commands":[{"id":"file.open-project-solution","label":"Project/Solution...","shortcut":"Ctrl+Shift+O","isImplemented":true,"parameters":[{"name":"path","description":"d","type":"path","isRequired":false}],"agentAccess":{"kind":"needsPermissions","permissions":[{"name":"Run Programs","description":"d","isOn":false,"forArgument":null}]}}]}}"#,
        ),
    ];

    for (response, expected) in cases {
        // Act
        let text = serde_json::to_string(&response).expect("responses can be written");

        // Assert
        assert_eq!(text, expected);
        assert_eq!(serde_json::from_str::<AutomationResponse>(&text).ok(), Some(response));
    }
}

#[test]
fn deserialize_when_message_is_hostile_should_fail() {
    // Arrange
    let cases = [
        r#"{"type":"commandRun","body":{"outcome":{"kind":"done"}}}"#,
        r#"{"type":"commandRun","body":{"outcome":{"kind":"asked","question":-1,"message":"m"}}}"#,
        r#"{"type":"commandRun","body":{"outcome":{"kind":"asked","message":"m"}}}"#,
        r#"{"type":"error","body":{"message":"m","code":1}}"#,
        r#"{"type":"states","body":{"states":[{"id":"a","description":"d","isLong":true,"rowCount":3}]}}"#,
        r#"{"type":"states","body":{"states":[{"id":"a","description":"d","isLong":"yes"}]}}"#,
        "[]",
        "null",
    ];

    for text in cases {
        // Act
        let response = serde_json::from_str::<AutomationResponse>(text);

        // Assert
        assert!(response.is_err(), "case: {text}");
    }
}
