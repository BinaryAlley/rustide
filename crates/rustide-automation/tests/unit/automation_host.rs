//! Unit tests for answering automation requests.

use std::{collections::BTreeMap, rc::Rc};

use gpui::TestAppContext;
use rustide_commands::{Command, CommandId, CommandParameter, ParameterKind};
use rustide_user_interface::{CommandDispatcher, CommandHandler, StateRegistry, StatusMessage};
use serde_json::json;

use crate::{AutomationRequest, AutomationResponse, CommandDescription, ParameterDescription, ParameterType, RunOutcome, StateDescription, answer_request};

/// The parameters of the test command: an optional path.
const PATH_PARAMETERS: &[CommandParameter] = &[CommandParameter { name: "path", description: "A path.", kind: ParameterKind::Path, is_required: false }];

/// Registers the commands and state the tests use.
fn register(app: &mut gpui::App) -> Result<(), String> {
    let handler: CommandHandler = Rc::new(|arguments, handler_app| {
        if arguments.get("path") == Some("/refused") {
            return Err("refused".to_owned());
        }
        StatusMessage::set(handler_app, "Done");
        Ok(())
    });
    CommandDispatcher::register(app, Command::new(CommandId::new("test.run"), "Run").with_shortcut("F5").with_parameters(PATH_PARAMETERS), Some(handler))
        .map_err(|error| error.to_string())?;
    CommandDispatcher::register(app, Command::new(CommandId::new("test.later"), "Later").not_implemented(), None).map_err(|error| error.to_string())?;
    StateRegistry::register(app, "test.state", "A state.", Rc::new(|_| json!({ "answer": 42 }))).map_err(str::to_owned)
}

#[test]
fn answer_request_when_listing_should_describe_commands_and_states() {
    // Arrange
    let context = TestAppContext::single();
    context.update(register).expect("the ids are new");

    // Act
    let commands = context.update(|app| answer_request(AutomationRequest::ListCommands, app));
    let states = context.update(|app| answer_request(AutomationRequest::ListStates, app));

    // Assert
    assert_eq!(
        commands,
        AutomationResponse::Commands {
            commands: vec![
                CommandDescription { id: "test.later".to_owned(), label: "Later".to_owned(), shortcut: None, is_implemented: false, parameters: Vec::new() },
                CommandDescription {
                    id: "test.run".to_owned(),
                    label: "Run".to_owned(),
                    shortcut: Some("F5".to_owned()),
                    is_implemented: true,
                    parameters: vec![ParameterDescription {
                        name: "path".to_owned(),
                        description: "A path.".to_owned(),
                        parameter_type: ParameterType::Path,
                        is_required: false
                    }],
                },
            ],
        }
    );
    assert_eq!(states, AutomationResponse::States { states: vec![StateDescription { id: "test.state".to_owned(), description: "A state.".to_owned() }] });
}

#[test]
fn answer_request_when_running_commands_should_report_each_outcome() {
    // Arrange
    let context = TestAppContext::single();
    context.update(register).expect("the ids are new");
    let run = |command: &str, arguments: &[(&str, &str)]| AutomationRequest::RunCommand {
        command: command.to_owned(),
        arguments: arguments.iter().map(|(name, value)| ((*name).to_owned(), (*value).to_owned())).collect::<BTreeMap<_, _>>(),
    };

    // Act
    let completed = context.update(|app| answer_request(run("test.run", &[]), app));
    let failed = context.update(|app| answer_request(run("test.run", &[("path", "/refused")]), app));
    let unknown_argument = context.update(|app| answer_request(run("test.run", &[("colour", "red")]), app));
    let not_implemented = context.update(|app| answer_request(run("test.later", &[]), app));
    let unknown = context.update(|app| answer_request(run("test.missing", &[]), app));

    // Assert
    assert_eq!(completed, AutomationResponse::CommandRun { outcome: RunOutcome::Completed { status_message: "Done".to_owned() } });
    assert_eq!(failed, AutomationResponse::CommandRun { outcome: RunOutcome::Failed { message: "refused".to_owned() } });
    assert!(matches!(unknown_argument, AutomationResponse::CommandRun { outcome: RunOutcome::Failed { message } } if message.contains("colour")));
    assert_eq!(
        not_implemented,
        AutomationResponse::CommandRun { outcome: RunOutcome::NotImplemented { message: "Later is not available in Rustide yet.".to_owned() } }
    );
    assert_eq!(unknown, AutomationResponse::CommandRun { outcome: RunOutcome::UnknownCommand });
}

#[test]
fn answer_request_when_reading_states_should_return_the_value_or_an_error() {
    // Arrange
    let context = TestAppContext::single();
    context.update(register).expect("the ids are new");

    // Act
    let known = context.update(|app| answer_request(AutomationRequest::ReadState { state: "test.state".to_owned() }, app));
    let unknown = context.update(|app| answer_request(AutomationRequest::ReadState { state: "test.missing".to_owned() }, app));

    // Assert
    assert_eq!(known, AutomationResponse::State { state: "test.state".to_owned(), value: json!({ "answer": 42 }) });
    assert!(matches!(unknown, AutomationResponse::Error { message } if message.contains("test.missing")));
}
