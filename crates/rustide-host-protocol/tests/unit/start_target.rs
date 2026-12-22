//! Unit tests for [`StartTarget`].

use proptest::{collection, prelude::*};

use crate::StartTarget;

/// Covers STARTBAR-015.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let start_target = StartTarget {
        command: "C:/Program Files/dotnet/dotnet.exe".to_owned(),
        arguments: vec!["exec".to_owned(), "C:/Sample App/bin/Debug/net10.0/Sample.App.dll".to_owned()],
        working_directory: "C:/Sample App".to_owned(),
        is_console_program: true,
    };

    // Act
    let json = serde_json::to_string(&start_target).expect("a start target always serializes");

    // Assert
    assert_eq!(
        json,
        concat!(
            r#"{"command":"C:/Program Files/dotnet/dotnet.exe","arguments":["exec","C:/Sample App/bin/Debug/net10.0/Sample.App.dll"],"#,
            r#""workingDirectory":"C:/Sample App","isConsoleProgram":true}"#,
        )
    );
}

/// Covers STARTBAR-015.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<StartTarget>(r#"{"command":"a","arguments":[],"workingDirectory":"b","isConsoleProgram":false,"extra":1}"#);

    // Assert
    let error = result.expect_err("a start target with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers STARTBAR-015.
#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Arrange
    let cases = [
        ("command", r#"{"arguments":[],"workingDirectory":"b","isConsoleProgram":false}"#),
        ("arguments", r#"{"command":"a","workingDirectory":"b","isConsoleProgram":false}"#),
        ("workingDirectory", r#"{"command":"a","arguments":[],"isConsoleProgram":false}"#),
        ("isConsoleProgram", r#"{"command":"a","arguments":[],"workingDirectory":"b"}"#),
    ];

    for (field, json) in cases {
        // Act
        let result = serde_json::from_str::<StartTarget>(json);

        // Assert
        let error = result.expect_err("a start target without a required field must be rejected");
        assert!(error.to_string().contains(field), "case: {field}, unexpected error: {error}");
    }
}

proptest! {
    /// Covers STARTBAR-015.
    #[test]
    fn deserialize_when_given_serialized_start_target_should_return_the_same_start_target(
        command in "\\PC{0,32}",
        arguments in collection::vec("\\PC{0,16}", 0..=4),
        working_directory in "\\PC{0,32}",
        is_console_program in any::<bool>(),
    ) {
        // Arrange
        let start_target = StartTarget { command, arguments, working_directory, is_console_program };
        let json = serde_json::to_string(&start_target).expect("a start target always serializes");

        // Act
        let round_tripped: StartTarget = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, start_target);
    }
}
