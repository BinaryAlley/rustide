//! Unit tests for [`AutomationToolset`].

use std::{collections::BTreeMap, fs, slice};

use rustide_automation::{
    AgentAccessDescription, AutomationError, AutomationRequest, AutomationResponse, CommandDescription, ParameterDescription, ParameterType,
    PermissionDescription, RunOutcome, StateDescription, fixtures::FakeAutomationClient,
};
use serde_json::{Map, Value, json};
use tempfile::TempDir;

use crate::{automation_toolset::AutomationToolset, error::JsonRpcError};

#[test]
fn list_when_commands_and_states_are_registered_should_return_one_tool_each_commands_first() {
    // Arrange
    let client = FakeAutomationClient::default();
    client.push_response(Ok(AutomationResponse::Commands {
        commands: vec![CommandDescription {
            id: "file.exit".to_owned(),
            label: "Exit".to_owned(),
            shortcut: None,
            is_implemented: true,
            parameters: Vec::new(),
            agent_access: AgentAccessDescription::Harmless,
            result_note: None,
        }],
    }));
    client.push_response(Ok(AutomationResponse::States {
        states: vec![StateDescription { id: "workspace.solution".to_owned(), description: "The open solution.".to_owned(), is_long: false }],
    }));
    let toolset = AutomationToolset::new(&client, &[]);

    // Act
    let tools = toolset.list().expect("both lists were answered");

    // Assert
    let names: Vec<Value> = tools.iter().map(|tool| tool.to_json()["name"].clone()).collect();
    assert_eq!(names, [json!("command_file_exit"), json!("state_workspace_solution")]);
    assert_eq!(client.requests(), [AutomationRequest::ListCommands, AutomationRequest::ListStates]);
}

#[test]
fn list_when_an_identifier_cannot_be_a_tool_name_should_leave_it_out() {
    // Arrange
    let client = FakeAutomationClient::default();
    client.push_response(Ok(AutomationResponse::Commands {
        commands: vec![CommandDescription {
            id: "File_Exit".to_owned(),
            label: "Exit".to_owned(),
            shortcut: None,
            is_implemented: true,
            parameters: Vec::new(),
            agent_access: AgentAccessDescription::Harmless,
            result_note: None,
        }],
    }));
    client.push_response(Ok(AutomationResponse::States {
        states: vec![StateDescription { id: "workspace_solution".to_owned(), description: "The open solution.".to_owned(), is_long: false }],
    }));
    let toolset = AutomationToolset::new(&client, &[]);

    // Act
    let tools = toolset.list().expect("both lists were answered");

    // Assert
    assert_eq!(tools, Vec::new());
}

#[test]
fn list_when_rustide_cannot_list_should_return_an_internal_error() {
    // Arrange
    let cases = [
        ("commands unreachable", vec![Err(AutomationError::ConnectionFailed { reason: "refused".to_owned() })]),
        ("commands refused", vec![Ok(AutomationResponse::Error { message: "busy".to_owned() })]),
        ("commands answered with the wrong kind", vec![Ok(AutomationResponse::States { states: Vec::new() })]),
        (
            "states unreachable",
            vec![Ok(AutomationResponse::Commands { commands: Vec::new() }), Err(AutomationError::Disconnected { reason: "closed".to_owned() })],
        ),
        (
            "states answered with the wrong kind",
            vec![Ok(AutomationResponse::Commands { commands: Vec::new() }), Ok(AutomationResponse::Commands { commands: Vec::new() })],
        ),
    ];

    for (case, responses) in cases {
        let client = FakeAutomationClient::default();
        for response in responses {
            client.push_response(response);
        }
        let toolset = AutomationToolset::new(&client, &[]);

        // Act
        let result = toolset.list();

        // Assert
        assert!(matches!(result, Err(JsonRpcError::InternalError { .. })), "case: {case}, unexpected result: {result:?}");
    }
}

#[test]
fn call_when_name_is_not_a_tool_name_should_return_invalid_params_without_sending_anything() {
    // Arrange
    let client = FakeAutomationClient::default();
    let toolset = AutomationToolset::new(&client, &[]);

    // Act
    let result = toolset.call("get_weather", &Map::new());

    // Assert
    assert!(matches!(result, Err(JsonRpcError::InvalidParams { .. })), "unexpected result: {result:?}");
    assert_eq!(client.requests(), Vec::<AutomationRequest>::new());
}

#[test]
fn call_when_an_argument_is_not_a_string_should_return_invalid_params_without_sending_anything() {
    // Arrange
    let client = FakeAutomationClient::default();
    let toolset = AutomationToolset::new(&client, &[]);
    let cases = [("null", json!(null)), ("boolean", json!(true)), ("number", json!(42)), ("array", json!(["a"])), ("object", json!({ "a": "b" }))];

    for (case, value) in cases {
        let mut arguments = Map::new();
        arguments.insert("path".to_owned(), value);

        // Act
        let result = toolset.call("command_file_open", &arguments);

        // Assert
        assert!(matches!(result, Err(JsonRpcError::InvalidParams { .. })), "case: {case}, unexpected result: {result:?}");
    }
    assert_eq!(client.requests(), Vec::<AutomationRequest>::new());
}

#[test]
fn call_when_command_completes_should_return_its_outcome_and_send_the_arguments() {
    // Arrange
    let client = FakeAutomationClient::default();
    client.push_response(Ok(AutomationResponse::Commands {
        commands: vec![CommandDescription {
            id: "edit.go-to-line".to_owned(),
            label: "Go To Line...".to_owned(),
            shortcut: Some("Ctrl+G".to_owned()),
            is_implemented: true,
            parameters: vec![ParameterDescription {
                name: "line".to_owned(),
                description: "The line to go to.".to_owned(),
                parameter_type: ParameterType::Text,
                is_required: true,
            }],
            agent_access: AgentAccessDescription::Harmless,
            result_note: None,
        }],
    }));
    client.push_response(Ok(AutomationResponse::CommandRun { outcome: RunOutcome::Completed { status_message: "Ready".to_owned() } }));
    let toolset = AutomationToolset::new(&client, &[]);
    let mut arguments = Map::new();
    arguments.insert("line".to_owned(), json!("12"));

    // Act
    let result = toolset.call("command_edit_go-to-line", &arguments).expect("the tool exists and the arguments match");

    // Assert
    assert_eq!(result.to_json()["isError"], false);
    assert_eq!(result.to_json()["content"][0]["text"], r#"{"kind":"completed","statusMessage":"Ready"}"#);
    assert_eq!(
        client.requests(),
        [
            AutomationRequest::ListCommands,
            AutomationRequest::RunCommand { command: "edit.go-to-line".to_owned(), arguments: BTreeMap::from([("line".to_owned(), "12".to_owned())]) },
        ]
    );
}

#[test]
fn call_when_command_is_not_registered_should_return_invalid_params_without_running_anything() {
    // Arrange
    let client = FakeAutomationClient::default();
    client.push_response(Ok(AutomationResponse::Commands { commands: Vec::new() }));
    let toolset = AutomationToolset::new(&client, &[]);

    // Act
    let result = toolset.call("command_file_exit", &Map::new());

    // Assert
    assert!(matches!(result, Err(JsonRpcError::InvalidParams { .. })), "unexpected result: {result:?}");
    assert_eq!(client.requests(), [AutomationRequest::ListCommands]);
}

#[test]
fn call_when_arguments_do_not_match_the_parameters_should_return_invalid_params_without_running_anything() {
    // Arrange
    let cases = [("unknown argument", vec![("line", "12"), ("column", "3")]), ("missing required argument", Vec::new())];

    for (case, argument_pairs) in cases {
        let client = FakeAutomationClient::default();
        client.push_response(Ok(AutomationResponse::Commands {
            commands: vec![CommandDescription {
                id: "edit.go-to-line".to_owned(),
                label: "Go To Line...".to_owned(),
                shortcut: None,
                is_implemented: true,
                parameters: vec![ParameterDescription {
                    name: "line".to_owned(),
                    description: "The line to go to.".to_owned(),
                    parameter_type: ParameterType::Text,
                    is_required: true,
                }],
                agent_access: AgentAccessDescription::Harmless,
                result_note: None,
            }],
        }));
        let toolset = AutomationToolset::new(&client, &[]);
        let arguments: Map<String, Value> = argument_pairs.into_iter().map(|(name, value)| (name.to_owned(), json!(value))).collect();

        // Act
        let result = toolset.call("command_edit_go-to-line", &arguments);

        // Assert
        assert!(matches!(result, Err(JsonRpcError::InvalidParams { .. })), "case: {case}, unexpected result: {result:?}");
        assert_eq!(client.requests(), [AutomationRequest::ListCommands], "case: {case}");
    }
}

#[test]
fn call_when_command_does_not_do_its_work_should_return_an_error_result() {
    // Arrange
    let cases = [
        ("not implemented", Ok(AutomationResponse::CommandRun { outcome: RunOutcome::NotImplemented { message: "Not yet".to_owned() } })),
        ("failed", Ok(AutomationResponse::CommandRun { outcome: RunOutcome::Failed { message: "Busy".to_owned() } })),
        ("unknown command", Ok(AutomationResponse::CommandRun { outcome: RunOutcome::UnknownCommand })),
        ("refused", Ok(AutomationResponse::Error { message: "refused".to_owned() })),
        ("wrong kind of answer", Ok(AutomationResponse::States { states: Vec::new() })),
        ("disconnected while running", Err(AutomationError::Disconnected { reason: "closed".to_owned() })),
    ];

    for (case, run_response) in cases {
        let client = FakeAutomationClient::default();
        client.push_response(Ok(AutomationResponse::Commands {
            commands: vec![CommandDescription {
                id: "file.exit".to_owned(),
                label: "Exit".to_owned(),
                shortcut: None,
                is_implemented: true,
                parameters: Vec::new(),
                agent_access: AgentAccessDescription::Harmless,
                result_note: None,
            }],
        }));
        client.push_response(run_response);
        let toolset = AutomationToolset::new(&client, &[]);

        // Act
        let result = toolset.call("command_file_exit", &Map::new()).expect("the tool exists and takes no arguments");

        // Assert
        assert_eq!(result.to_json()["isError"], true, "case: {case}");
    }
}

#[test]
fn call_when_commands_cannot_be_listed_should_return_an_error_result_without_running_anything() {
    // Arrange
    let client = FakeAutomationClient::default();
    client.push_response(Err(AutomationError::ConnectionFailed { reason: "refused".to_owned() }));
    let toolset = AutomationToolset::new(&client, &[]);

    // Act
    let result = toolset.call("command_file_exit", &Map::new()).expect("a failure to reach Rustide is a tool result");

    // Assert
    assert_eq!(result.to_json()["isError"], true);
    assert_eq!(client.requests(), [AutomationRequest::ListCommands]);
}

#[test]
fn call_when_path_is_inside_an_allowed_folder_should_run_without_reading_the_solution() {
    // Arrange
    let allowed_folder = TempDir::new().expect("a temporary folder can be created");
    let path = allowed_folder.path().join("App.sln").to_string_lossy().into_owned();
    let client = FakeAutomationClient::default();
    client.push_response(Ok(AutomationResponse::Commands {
        commands: vec![CommandDescription {
            id: "file.open".to_owned(),
            label: "Open File...".to_owned(),
            shortcut: None,
            is_implemented: true,
            parameters: vec![ParameterDescription {
                name: "path".to_owned(),
                description: "The file to open.".to_owned(),
                parameter_type: ParameterType::Path,
                is_required: true,
            }],
            agent_access: AgentAccessDescription::Harmless,
            result_note: None,
        }],
    }));
    client.push_response(Ok(AutomationResponse::CommandRun { outcome: RunOutcome::Completed { status_message: "Ready".to_owned() } }));
    let toolset = AutomationToolset::new(&client, &[allowed_folder.path().to_path_buf()]);
    let mut arguments = Map::new();
    arguments.insert("path".to_owned(), json!(path));

    // Act
    let result = toolset.call("command_file_open", &arguments).expect("the tool exists and the arguments match");

    // Assert
    assert_eq!(result.to_json()["isError"], false);
    assert_eq!(
        client.requests(),
        [
            AutomationRequest::ListCommands,
            AutomationRequest::RunCommand { command: "file.open".to_owned(), arguments: BTreeMap::from([("path".to_owned(), path)]) },
        ]
    );
}

#[test]
fn call_when_path_is_inside_the_solution_folder_should_read_the_solution_and_run() {
    // Arrange
    let solution_folder = TempDir::new().expect("a temporary folder can be created");
    let path = solution_folder.path().join("App").join("Program.cs").to_string_lossy().into_owned();
    let client = FakeAutomationClient::default();
    client.push_response(Ok(AutomationResponse::Commands {
        commands: vec![CommandDescription {
            id: "file.open".to_owned(),
            label: "Open File...".to_owned(),
            shortcut: None,
            is_implemented: true,
            parameters: vec![ParameterDescription {
                name: "path".to_owned(),
                description: "The file to open.".to_owned(),
                parameter_type: ParameterType::Path,
                is_required: true,
            }],
            agent_access: AgentAccessDescription::Harmless,
            result_note: None,
        }],
    }));
    client.push_response(Ok(AutomationResponse::State {
        state: "workspace.solution".to_owned(),
        value: json!({ "folder": solution_folder.path().to_string_lossy(), "name": "App" }),
    }));
    client.push_response(Ok(AutomationResponse::CommandRun { outcome: RunOutcome::Completed { status_message: "Ready".to_owned() } }));
    let toolset = AutomationToolset::new(&client, &[]);
    let mut arguments = Map::new();
    arguments.insert("path".to_owned(), json!(path));

    // Act
    let result = toolset.call("command_file_open", &arguments).expect("the tool exists and the arguments match");

    // Assert
    assert_eq!(result.to_json()["isError"], false);
    assert_eq!(client.requests().get(1), Some(&AutomationRequest::ReadState { state: "workspace.solution".to_owned(), start: None, count: None }));
    assert_eq!(client.requests().len(), 3);
}

#[test]
fn call_when_path_is_not_accessible_should_return_an_error_result_without_running_the_command() {
    // Arrange
    let allowed_folder = TempDir::new().expect("a temporary folder can be created");
    let outside_folder = TempDir::new().expect("a temporary folder can be created");
    let outside_path = outside_folder.path().join("secret.txt").to_string_lossy().into_owned();
    let escaping_path = allowed_folder.path().join("..").join("secret.txt").to_string_lossy().into_owned();
    let cases = [
        ("no solution open", outside_path.clone(), Ok(AutomationResponse::State { state: "workspace.solution".to_owned(), value: Value::Null })),
        (
            "outside the solution folder",
            outside_path.clone(),
            Ok(AutomationResponse::State {
                state: "workspace.solution".to_owned(),
                value: json!({ "folder": allowed_folder.path().join("solution").to_string_lossy() }),
            }),
        ),
        (
            "solution state without a folder",
            outside_path.clone(),
            Ok(AutomationResponse::State { state: "workspace.solution".to_owned(), value: json!({ "name": "App" }) }),
        ),
        ("solution state refused", outside_path.clone(), Ok(AutomationResponse::Error { message: "unknown state".to_owned() })),
        ("solution state unreachable", outside_path, Err(AutomationError::Disconnected { reason: "closed".to_owned() })),
        ("relative path", "secret.txt".to_owned(), Ok(AutomationResponse::State { state: "workspace.solution".to_owned(), value: Value::Null })),
        ("parent segments", escaping_path, Ok(AutomationResponse::State { state: "workspace.solution".to_owned(), value: Value::Null })),
    ];

    for (case, path, solution_response) in cases {
        let client = FakeAutomationClient::default();
        client.push_response(Ok(AutomationResponse::Commands {
            commands: vec![CommandDescription {
                id: "file.open".to_owned(),
                label: "Open File...".to_owned(),
                shortcut: None,
                is_implemented: true,
                parameters: vec![ParameterDescription {
                    name: "path".to_owned(),
                    description: "The file to open.".to_owned(),
                    parameter_type: ParameterType::Path,
                    is_required: true,
                }],
                agent_access: AgentAccessDescription::Harmless,
                result_note: None,
            }],
        }));
        client.push_response(solution_response);
        let toolset = AutomationToolset::new(&client, slice::from_ref(&allowed_folder.path().to_path_buf()));
        let mut arguments = Map::new();
        arguments.insert("path".to_owned(), json!(path));

        // Act
        let result = toolset.call("command_file_open", &arguments).expect("the tool exists and the arguments match");

        // Assert
        assert_eq!(result.to_json()["isError"], true, "case: {case}");
        assert!(!client.requests().iter().any(|request| matches!(request, AutomationRequest::RunCommand { .. })), "case: {case}");
    }
}

/// Covers ADR 0006, point 5, and AGENTS.md rule 63: the permission to open solutions does not reach beyond the folders the agent may use.
#[test]
fn call_when_a_solution_outside_the_folders_is_opened_with_the_permission_on_should_refuse_it_without_running_the_command() {
    // Arrange
    let allowed_folder = TempDir::new().expect("a temporary folder can be created");
    let outside_folder = TempDir::new().expect("a temporary folder can be created");
    let cases = [
        ("inside", allowed_folder.path().join("App.slnx"), false),
        ("outside", outside_folder.path().join("App.slnx"), true),
        ("climbing out", allowed_folder.path().join("..").join("App.slnx"), true),
    ];

    for (case, path, is_refused) in cases {
        let client = FakeAutomationClient::default();
        let permission =
            PermissionDescription { name: "Open Solutions".to_owned(), description: "Agents may open solutions.".to_owned(), is_on: true, for_argument: None };
        client.push_response(Ok(AutomationResponse::Commands {
            commands: vec![CommandDescription {
                id: "file.open-project-solution".to_owned(),
                label: "Project/Solution...".to_owned(),
                shortcut: None,
                is_implemented: true,
                parameters: vec![ParameterDescription {
                    name: "path".to_owned(),
                    description: "The solution to open.".to_owned(),
                    parameter_type: ParameterType::Path,
                    is_required: false,
                }],
                agent_access: AgentAccessDescription::NeedsPermissions { permissions: vec![permission] },
                result_note: None,
            }],
        }));
        if is_refused {
            client.push_response(Ok(AutomationResponse::State { state: "workspace.solution".to_owned(), value: Value::Null }));
        }
        client.push_response(Ok(AutomationResponse::CommandRun { outcome: RunOutcome::Completed { status_message: "Ready".to_owned() } }));
        let toolset = AutomationToolset::new(&client, slice::from_ref(&allowed_folder.path().to_path_buf()));
        let mut arguments = Map::new();
        arguments.insert("path".to_owned(), json!(path.to_string_lossy()));

        // Act
        let result = toolset.call("command_file_open-project-solution", &arguments).expect("the tool exists and the arguments match");

        // Assert
        let has_run = client.requests().iter().any(|request| matches!(request, AutomationRequest::RunCommand { .. }));
        assert_eq!((result.to_json()["isError"] == true, has_run), (is_refused, !is_refused), "case: {case}");
    }
}

/// Covers GITBASE-098: the refusal says what it is about, and neither a permission nor a second argument opens a way around it.
#[test]
fn call_when_path_is_in_gits_folder_should_say_so_without_running_the_command() {
    // Arrange
    let folder = TempDir::new().expect("a temporary folder can be created");
    let ordinary = folder.path().join("Program.cs").to_string_lossy().into_owned();
    let closed = folder.path().join(".git").join("config").to_string_lossy().into_owned();
    let permission =
        PermissionDescription { name: "Delete Files".to_owned(), description: "Agents may delete files.".to_owned(), is_on: true, for_argument: None };
    let cases = [
        ("allowed folder", true, closed.clone(), ordinary.clone()),
        ("solution folder", false, closed.clone(), ordinary.clone()),
        ("second path, allowed folder", true, ordinary.clone(), closed.clone()),
        ("second path, solution folder", false, ordinary, closed),
    ];

    for (case, is_folder_allowed, source, target) in cases {
        let client = FakeAutomationClient::default();
        let parameter = |name: &str| ParameterDescription {
            name: name.to_owned(),
            description: "A file.".to_owned(),
            parameter_type: ParameterType::Path,
            is_required: true,
        };
        client.push_response(Ok(AutomationResponse::Commands {
            commands: vec![CommandDescription {
                id: "file.move".to_owned(),
                label: "Move File".to_owned(),
                shortcut: None,
                is_implemented: true,
                parameters: vec![parameter("source"), parameter("target")],
                agent_access: AgentAccessDescription::NeedsPermissions { permissions: vec![permission.clone()] },
                result_note: None,
            }],
        }));
        if !is_folder_allowed {
            client.push_response(Ok(AutomationResponse::State {
                state: "workspace.solution".to_owned(),
                value: json!({ "folder": folder.path().to_string_lossy() }),
            }));
        }
        client.push_response(Ok(AutomationResponse::CommandRun { outcome: RunOutcome::Completed { status_message: "Ready".to_owned() } }));
        let allowed_folders = if is_folder_allowed { vec![folder.path().to_path_buf()] } else { Vec::new() };
        let toolset = AutomationToolset::new(&client, &allowed_folders);
        let arguments = Map::from_iter([("source".to_owned(), json!(source)), ("target".to_owned(), json!(target))]);

        // Act
        let result = toolset.call("command_file_move", &arguments).expect("the tool exists and the arguments match").to_json();

        // Assert
        let text = result.pointer("/content/0/text").and_then(Value::as_str).unwrap_or_default();
        assert!(!client.requests().iter().any(|request| matches!(request, AutomationRequest::RunCommand { .. })), "case: {case}, it ran: {result}");
        assert_eq!(result["isError"], true, "case: {case}");
        assert!(text.contains("This did not run. AI agents cannot use Git's own data folder."), "case: {case}, text: {text}");
    }
}

#[test]
fn call_when_a_text_argument_looks_like_a_path_outside_should_not_check_it() {
    // Arrange
    let outside_folder = TempDir::new().expect("a temporary folder can be created");
    let client = FakeAutomationClient::default();
    client.push_response(Ok(AutomationResponse::Commands {
        commands: vec![CommandDescription {
            id: "edit.find".to_owned(),
            label: "Find".to_owned(),
            shortcut: None,
            is_implemented: true,
            parameters: vec![ParameterDescription {
                name: "text".to_owned(),
                description: "The text to find.".to_owned(),
                parameter_type: ParameterType::Text,
                is_required: true,
            }],
            agent_access: AgentAccessDescription::Harmless,
            result_note: None,
        }],
    }));
    client.push_response(Ok(AutomationResponse::CommandRun { outcome: RunOutcome::Completed { status_message: "Ready".to_owned() } }));
    let toolset = AutomationToolset::new(&client, &[]);
    let mut arguments = Map::new();
    arguments.insert("text".to_owned(), json!(outside_folder.path().to_string_lossy()));

    // Act
    let result = toolset.call("command_edit_find", &arguments).expect("the tool exists and the arguments match");

    // Assert
    assert_eq!(result.to_json()["isError"], false);
    assert_eq!(client.requests().len(), 2);
}

#[test]
fn call_when_state_is_read_should_return_its_value_as_json() {
    // Arrange
    let client = FakeAutomationClient::default();
    client.push_response(Ok(AutomationResponse::State { state: "workspace.solution".to_owned(), value: json!({ "name": "App" }) }));
    let toolset = AutomationToolset::new(&client, &[]);

    // Act
    let result = toolset.call("state_workspace_solution", &Map::new()).expect("state tools take no arguments");

    // Assert
    assert_eq!(result.to_json(), json!({ "content": [{ "type": "text", "text": r#"{"name":"App"}"# }], "isError": false }));
    assert_eq!(client.requests(), [AutomationRequest::ReadState { state: "workspace.solution".to_owned(), start: None, count: None }]);
}

#[test]
fn call_when_state_cannot_be_read_should_return_an_error_result() {
    // Arrange
    let cases = [
        ("unreachable", Err(AutomationError::ConnectionFailed { reason: "refused".to_owned() })),
        ("refused", Ok(AutomationResponse::Error { message: "unknown state".to_owned() })),
        ("wrong kind of answer", Ok(AutomationResponse::Commands { commands: Vec::new() })),
    ];

    for (case, response) in cases {
        let client = FakeAutomationClient::default();
        client.push_response(response);
        let toolset = AutomationToolset::new(&client, &[]);

        // Act
        let result = toolset.call("state_workspace_solution", &Map::new()).expect("state tools take no arguments");

        // Assert
        assert_eq!(result.to_json()["isError"], true, "case: {case}");
    }
}

#[test]
fn call_when_state_tool_is_given_arguments_should_return_invalid_params_without_reading() {
    // Arrange
    let client = FakeAutomationClient::default();
    let toolset = AutomationToolset::new(&client, &[]);
    let mut arguments = Map::new();
    arguments.insert("filter".to_owned(), json!("all"));

    // Act
    let result = toolset.call("state_workspace_solution", &arguments);

    // Assert
    assert!(matches!(result, Err(JsonRpcError::InvalidParams { .. })), "unexpected result: {result:?}");
    assert_eq!(client.requests(), Vec::<AutomationRequest>::new());
}

/// Covers LONGSTATE-010 and LONGSTATE-041: numbers and text mean the same, and what is left out is not sent.
#[test]
fn call_when_a_part_of_a_state_is_read_should_send_the_start_and_count_it_was_given() {
    // Arrange
    let largest = usize::MAX;
    let cases = [
        (json!({ "start": 400, "count": 50 }), Some(400), Some(50)),
        (json!({ "start": "400", "count": "50" }), Some(400), Some(50)),
        (json!({ "start": 400, "count": "50" }), Some(400), Some(50)),
        (json!({ "start": 0 }), Some(0), None),
        (json!({ "count": "0" }), None, Some(0)),
        (json!({ "start": largest, "count": largest }), Some(largest), Some(largest)),
        (json!({ "start": largest.to_string(), "count": largest.to_string() }), Some(largest), Some(largest)),
    ];

    for (arguments, start, count) in cases {
        let client = FakeAutomationClient::default();
        client.push_response(Ok(AutomationResponse::State { state: "solution-explorer.tree".to_owned(), value: json!({ "rowCount": 3 }) }));
        let toolset = AutomationToolset::new(&client, &[]);

        // Act
        let result = toolset.call("state_solution-explorer_tree", arguments.as_object().expect("the arguments are an object"));

        // Assert
        let result = result.unwrap_or_else(|error| panic!("{arguments} was refused: {error}"));
        assert_eq!(result.to_json(), json!({ "content": [{ "type": "text", "text": r#"{"rowCount":3}"# }], "isError": false }), "{arguments}");
        assert_eq!(client.requests(), [AutomationRequest::ReadState { state: "solution-explorer.tree".to_owned(), start, count }], "{arguments}");
    }
}

/// Covers LONGSTATE-014.
#[test]
fn call_when_start_or_count_is_not_a_whole_number_should_refuse_it_by_name_without_sending_anything() {
    // Arrange
    let client = FakeAutomationClient::default();
    let toolset = AutomationToolset::new(&client, &[]);
    let values = [
        json!(-1),
        json!(1.5),
        json!("-1"),
        json!("1.5"),
        json!(""),
        json!(" "),
        json!("abc"),
        json!("5 rows"),
        json!(null),
        json!(true),
        json!([5]),
        json!({ "value": 5 }),
    ];

    for (argument, other) in [("start", "count"), ("count", "start")] {
        for value in &values {
            let arguments = Map::from_iter([(argument.to_owned(), value.clone()), (other.to_owned(), json!(5))]);

            // Act
            let result = toolset.call("state_solution-explorer_tree", &arguments);

            // Assert
            let names_it = |reason: &str| reason.contains(argument);
            assert!(matches!(&result, Err(JsonRpcError::InvalidParams { reason }) if names_it(reason)), "{argument}: {value}: {result:?}");
        }
    }
    assert_eq!(client.requests(), Vec::<AutomationRequest>::new());
}

/// Covers LONGSTATE-014: any other argument is refused, next to valid ones too.
#[test]
fn call_when_a_state_is_read_with_another_argument_should_refuse_it_by_name_without_sending_anything() {
    // Arrange
    let client = FakeAutomationClient::default();
    let toolset = AutomationToolset::new(&client, &[]);
    let cases = [json!({ "offset": 5 }), json!({ "offset": "5" }), json!({ "start": 1, "count": 2, "offset": "5" })];

    for tool in ["state_solution-explorer_tree", "state_workspace_solution"] {
        for arguments in &cases {
            // Act
            let result = toolset.call(tool, arguments.as_object().expect("the arguments are an object"));

            // Assert
            assert!(matches!(&result, Err(JsonRpcError::InvalidParams { reason }) if reason.contains("offset")), "{tool}: {arguments}: {result:?}");
        }
    }
    assert_eq!(client.requests(), Vec::<AutomationRequest>::new());
}

/// Covers LONGSTATE-014: the running Rustide knows which states are long, and the agent reads why it refused.
#[test]
fn call_when_rustide_refuses_the_part_should_return_its_message_as_an_error_result() {
    // Arrange
    let client = FakeAutomationClient::default();
    client.push_response(Ok(AutomationResponse::Error { message: "this state takes no start".to_owned() }));
    let toolset = AutomationToolset::new(&client, &[]);
    let arguments = Map::from_iter([("start".to_owned(), json!(5))]);

    // Act
    let result = toolset.call("state_workspace_solution", &arguments).expect("a refusal by Rustide is a tool result");

    // Assert
    assert_eq!(result.to_json(), json!({ "content": [{ "type": "text", "text": "this state takes no start" }], "isError": true }));
    assert_eq!(client.requests().len(), 1);
}

/// Covers LONGSTATE-041: the forms a number can have.
#[test]
fn call_when_start_is_a_whole_number_in_another_form_should_send_the_number() {
    // Arrange
    let cases = [
        (r#"{ "start": 5.0 }"#, 5),
        (r#"{ "start": 0.0 }"#, 0),
        (r#"{ "start": 1e3 }"#, 1_000),
        (r#"{ "start": "0" }"#, 0),
        (r#"{ "start": "007" }"#, 7),
        (r#"{ "start": "00000000000000000000000000000000000000400" }"#, 400),
    ];

    for (arguments, start) in cases {
        let client = FakeAutomationClient::default();
        client.push_response(Ok(AutomationResponse::State { state: "solution-explorer.tree".to_owned(), value: json!({}) }));
        let toolset = AutomationToolset::new(&client, &[]);
        let arguments: Map<String, Value> = serde_json::from_str(arguments).expect("the arguments are an object");

        // Act
        let result = toolset.call("state_solution-explorer_tree", &arguments);

        // Assert
        assert!(result.is_ok(), "{arguments:?}: {result:?}");
        assert_eq!(client.requests(), [AutomationRequest::ReadState { state: "solution-explorer.tree".to_owned(), start: Some(start), count: None }]);
    }
}

/// Covers LONGSTATE-014 and LONGSTATE-041: signs, spaces, other digits and numbers that are too large.
#[test]
fn call_when_count_has_another_form_or_is_too_large_should_refuse_it_by_name_without_sending_anything() {
    // Arrange
    let client = FakeAutomationClient::default();
    let toolset = AutomationToolset::new(&client, &[]);
    let cases = [
        r#"{ "count": "+5" }"#,
        r#"{ "count": " 5" }"#,
        r#"{ "count": "5 " }"#,
        r#"{ "count": "5.0" }"#,
        r#"{ "count": "1e3" }"#,
        r#"{ "count": "0x10" }"#,
        r#"{ "count": "1_000" }"#,
        r#"{ "count": "٥" }"#,
        r#"{ "count": -5.0 }"#,
        r#"{ "count": 5e-1 }"#,
        r#"{ "count": 1e300 }"#,
        r#"{ "count": 18446744073709551616 }"#,
        r#"{ "count": "18446744073709551616" }"#,
    ];

    for arguments in cases {
        let arguments: Map<String, Value> = serde_json::from_str(arguments).expect("the arguments are an object");

        // Act
        let result = toolset.call("state_solution-explorer_tree", &arguments);

        // Assert
        assert!(matches!(&result, Err(JsonRpcError::InvalidParams { reason }) if reason.contains("count")), "{arguments:?}: {result:?}");
    }
    assert_eq!(client.requests(), Vec::<AutomationRequest>::new());
}

/// Covers MCPOPTIONS-062: the refusal of a path outside the folders is the same whatever is there, except for the path that the agent gave itself.
#[test]
fn call_when_paths_are_outside_should_refuse_them_all_with_the_same_words() {
    // Arrange
    let outside_folder = TempDir::new().expect("a temporary folder can be created");
    fs::create_dir_all(outside_folder.path().join(".git")).expect("the folder can be made");
    fs::write(outside_folder.path().join("notes.txt"), "text").expect("the file can be written");
    let mut texts = Vec::new();

    for name in ["notes.txt", "missing.txt", ".git", ".git/config"] {
        let path = outside_folder.path().join(name).to_string_lossy().into_owned();
        let client = FakeAutomationClient::default();
        client.push_response(Ok(AutomationResponse::Commands {
            commands: vec![CommandDescription {
                id: "file.open".to_owned(),
                label: "Open File...".to_owned(),
                shortcut: None,
                result_note: None,
                is_implemented: true,
                parameters: vec![ParameterDescription {
                    name: "path".to_owned(),
                    description: "The file to open.".to_owned(),
                    parameter_type: ParameterType::Path,
                    is_required: true,
                }],
                agent_access: AgentAccessDescription::Harmless,
            }],
        }));
        client.push_response(Ok(AutomationResponse::State { state: "workspace.solution".to_owned(), value: Value::Null }));
        let toolset = AutomationToolset::new(&client, &[]);

        // Act
        let result = toolset.call("command_file_open", &Map::from_iter([("path".to_owned(), json!(path))])).expect("the tool exists").to_json();

        assert_eq!(result["isError"], true, "case: {name}");
        texts.push((name, result.pointer("/content/0/text").and_then(Value::as_str).unwrap_or_default().replace(&path, "the path")));
    }

    // Assert
    let first = texts.first().map_or_default(|(_, text)| text.clone());
    assert_ne!(first, "");
    assert_eq!(texts.iter().filter(|(_, text)| *text != first).collect::<Vec<_>>(), Vec::<&(&str, String)>::new(), "all say: {first}");
}
