//! Integration tests for what an agent is told when its command started an operation (GITBASE-082, BUILDBASE-051, FILEOP-213) or was disabled.

use std::{collections::BTreeMap, rc::Rc};

use gpui::{App, TestAppContext};
use rustide_automation::{AutomationRequest, AutomationResponse, RunOutcome, answer_request};
use rustide_commands::{Command, CommandError, CommandId};
use rustide_user_interface::CommandDispatcher;

/// The number of the operation that the test command starts.
const OPERATION: u64 = 7;

/// Registers a command that starts the operation [`OPERATION`].
fn register_fetch(app: &mut App) -> Result<(), CommandError> {
    CommandDispatcher::register_starting(app, Command::new(CommandId::new("test.fetch"), "Fetch"), Rc::new(|_, _| Ok(OPERATION)))
}

/// Returns the request of an agent to run the test command.
fn run_fetch() -> AutomationRequest {
    AutomationRequest::RunCommand { command: "test.fetch".to_owned(), arguments: BTreeMap::new() }
}

/// The agent gets the number to wait for, and never reads that the command is completed (AGENTS.md rule 30).
#[test]
fn answer_request_when_the_command_starts_an_operation_should_say_so_with_its_number() {
    // Arrange
    let context = TestAppContext::single();
    context.update(register_fetch).expect("the id is new");

    // Act
    let response = context.update(|app| answer_request(run_fetch(), app));

    // Assert
    assert_eq!(response, AutomationResponse::CommandRun { outcome: RunOutcome::Started { operation: OPERATION } });
}

/// An agent that asks while the command is disabled learns the reason, such as which operation is running (GITBASE-030).
#[test]
fn answer_request_when_the_command_is_disabled_should_give_the_reason_of_its_run_check() {
    // Arrange
    let context = TestAppContext::single();
    context.update(register_fetch).expect("the id is new");
    context.update(|app| {
        CommandDispatcher::set_enablement(app, CommandId::new("test.fetch"), Rc::new(|_| false));
        CommandDispatcher::set_run_check(app, CommandId::new("test.fetch"), Rc::new(|_| Err("Push is running.".to_owned())));
    });

    // Act
    let response = context.update(|app| answer_request(run_fetch(), app));

    // Assert
    assert_eq!(response, AutomationResponse::CommandRun { outcome: RunOutcome::Failed { message: "Push is running.".to_owned() } });
}

#[test]
fn serialize_when_an_operation_started_should_write_the_documented_wire_format() {
    for operation in [0, 7, u64::MAX] {
        // Arrange
        let response = AutomationResponse::CommandRun { outcome: RunOutcome::Started { operation } };

        // Act
        let text = serde_json::to_string(&response).expect("responses can be written");

        // Assert
        assert_eq!(text, format!(r#"{{"type":"commandRun","body":{{"outcome":{{"kind":"started","operation":{operation}}}}}}}"#));
        assert_eq!(serde_json::from_str::<AutomationResponse>(&text).ok(), Some(response));
    }
}

#[test]
fn deserialize_when_the_number_of_the_operation_is_hostile_should_fail() {
    // Arrange
    let cases = [
        r#"{"kind":"started"}"#,
        r#"{"kind":"started","operation":-1}"#,
        r#"{"kind":"started","operation":1.5}"#,
        r#"{"kind":"started","operation":"7"}"#,
        r#"{"kind":"started","operation":18446744073709551616}"#,
        r#"{"kind":"started","operation":7,"statusMessage":"Ready"}"#,
    ];

    for text in cases {
        // Act
        let outcome = serde_json::from_str::<RunOutcome>(text);

        // Assert
        assert!(outcome.is_err(), "case: {text}");
    }
}
