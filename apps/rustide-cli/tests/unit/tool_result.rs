//! Unit tests for [`ToolResult`].

use rustide_automation::RunOutcome;
use serde_json::json;

use crate::tool_result::ToolResult;

#[test]
fn from_run_outcome_when_command_completed_should_not_be_an_error() {
    // Arrange
    let outcome = RunOutcome::Completed { status_message: "Ready".to_owned() };

    // Act
    let result = ToolResult::from_run_outcome(&outcome);

    // Assert
    assert!(!result.is_error);
    assert_eq!(result.text, r#"{"kind":"completed","statusMessage":"Ready"}"#);
}

#[test]
fn from_run_outcome_when_command_did_not_do_its_work_should_be_an_error() {
    // Arrange
    let cases = [
        (
            "not implemented",
            RunOutcome::NotImplemented { message: "Not implemented yet".to_owned() },
            r#"{"kind":"notImplemented","message":"Not implemented yet"}"#,
        ),
        ("failed", RunOutcome::Failed { message: "The file does not exist".to_owned() }, r#"{"kind":"failed","message":"The file does not exist"}"#),
        ("unknown command", RunOutcome::UnknownCommand, r#"{"kind":"unknownCommand"}"#),
    ];

    for (case, outcome, expected_text) in cases {
        // Act
        let result = ToolResult::from_run_outcome(&outcome);

        // Assert
        assert!(result.is_error, "case: {case}");
        assert_eq!(result.text, expected_text, "case: {case}");
    }
}

#[test]
fn to_json_when_result_is_a_success_should_produce_one_text_content_and_is_error_false() {
    // Arrange
    let result = ToolResult::success("{}".to_owned());

    // Act
    let json = result.to_json();

    // Assert
    assert_eq!(json, json!({ "content": [{ "type": "text", "text": "{}" }], "isError": false }));
}

#[test]
fn to_json_when_result_is_a_failure_should_produce_one_text_content_and_is_error_true() {
    // Arrange
    let result = ToolResult::failure("cannot connect".to_owned());

    // Act
    let json = result.to_json();

    // Assert
    assert_eq!(json, json!({ "content": [{ "type": "text", "text": "cannot connect" }], "isError": true }));
}
