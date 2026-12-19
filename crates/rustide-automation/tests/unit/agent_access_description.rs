//! Unit tests for [`AgentAccessDescription`].

use crate::{AgentAccessDescription, PermissionDescription};

/// Covers ADR 0006, points 6 and 7, and QUESTION-062.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let commit = PermissionDescription { name: "Commit".to_owned(), description: "d".to_owned(), is_on: false, for_argument: None };
    let cases = [
        (AgentAccessDescription::Harmless, r#"{"kind":"harmless"}"#),
        (AgentAccessDescription::UserOnly { reason: "r".to_owned() }, r#"{"kind":"userOnly","reason":"r"}"#),
        (AgentAccessDescription::DependsOnState { explanation: "e".to_owned() }, r#"{"kind":"dependsOnState","explanation":"e"}"#),
        (
            AgentAccessDescription::NeedsPermissions { permissions: vec![commit] },
            r#"{"kind":"needsPermissions","permissions":[{"name":"Commit","description":"d","isOn":false,"forArgument":null}]}"#,
        ),
    ];

    for (access, expected) in cases {
        // Act
        let json = serde_json::to_string(&access).expect("it always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<AgentAccessDescription>(&json).ok(), Some(access));
    }
}

#[test]
fn deserialize_when_json_is_not_one_of_the_kinds_should_fail() {
    // Arrange
    let cases = [
        r#"{"kind":"allowed"}"#,
        "{}",
        r#"{"kind":"userOnly"}"#,
        r#"{"kind":"dependsOnState"}"#,
        r#"{"kind":"needsPermissions"}"#,
        r#"{"kind":"needsPermissions","permissions":[],"extra":true}"#,
    ];

    for json in cases {
        // Act
        let result = serde_json::from_str::<AgentAccessDescription>(json);

        // Assert
        assert!(result.is_err(), "case: {json}");
    }
}
