//! Integration tests for [`rustide_cli::serve_mcp`].

use std::{collections::BTreeMap, io::BufReader, slice};

use rustide_automation::{
    AgentAccessDescription, AutomationRequest, AutomationResponse, CommandDescription, ParameterDescription, ParameterType, RunOutcome, StateDescription,
    fixtures::FakeAutomationClient,
};
use rustide_cli::{McpServerError, fixtures::FakeBrokenStream, serve_mcp};
use serde_json::{Value, json};
use tempfile::TempDir;

#[test]
fn serve_mcp_when_an_agent_initializes_lists_and_calls_tools_should_drive_a_command_and_read_a_state() {
    // Arrange
    let solution_folder = TempDir::new().expect("a temporary folder can be created");
    let solution_path = solution_folder.path().join("App.sln").to_string_lossy().into_owned();
    let client = FakeAutomationClient::default();
    let open_command = CommandDescription {
        id: "file.open-project-solution".to_owned(),
        label: "Project/Solution...".to_owned(),
        shortcut: Some("Ctrl+Shift+O".to_owned()),
        is_implemented: true,
        parameters: vec![ParameterDescription {
            name: "path".to_owned(),
            description: "The solution file to open.".to_owned(),
            parameter_type: ParameterType::Path,
            is_required: true,
        }],
        agent_access: AgentAccessDescription::Harmless,
        result_note: None,
    };
    client.push_response(Ok(AutomationResponse::Commands { commands: vec![open_command.clone()] }));
    client.push_response(Ok(AutomationResponse::States {
        states: vec![StateDescription { id: "workspace.solution".to_owned(), description: "The open solution.".to_owned(), is_long: false }],
    }));
    client.push_response(Ok(AutomationResponse::Commands { commands: vec![open_command] }));
    client.push_response(Ok(AutomationResponse::CommandRun { outcome: RunOutcome::Completed { status_message: "Loading App.sln".to_owned() } }));
    client.push_response(Ok(AutomationResponse::State { state: "workspace.solution".to_owned(), value: json!({ "name": "App" }) }));
    let input = [
        json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "agent", "version": "1" } } }),
        json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "command_file_open-project-solution", "arguments": { "path": solution_path } } }),
        json!({ "jsonrpc": "2.0", "id": 4, "method": "tools/call", "params": { "name": "state_workspace_solution", "arguments": {} } }),
    ]
    .iter()
    .map(Value::to_string)
    .collect::<Vec<_>>()
    .join("\n");
    let mut output = Vec::new();

    // Act
    let result = serve_mcp(input.as_bytes(), &mut output, &client, slice::from_ref(&solution_folder.path().to_path_buf()));

    // Assert
    assert!(matches!(result, Ok(())), "unexpected result: {result:?}");
    let answers: Vec<Value> = String::from_utf8(output)
        .expect("answers are UTF-8")
        .lines()
        .map(|line| serde_json::from_str(line).expect("every answer line is one JSON message"))
        .collect();
    assert_eq!(answers.iter().map(|answer| answer["id"].clone()).collect::<Vec<_>>(), [json!(1), json!(2), json!(3), json!(4)]);
    assert_eq!(answers[0]["result"]["protocolVersion"], "2025-06-18");
    assert_eq!(answers[1]["result"]["tools"][0]["name"], "command_file_open-project-solution");
    assert_eq!(answers[1]["result"]["tools"][1]["name"], "state_workspace_solution");
    assert_eq!(answers[2]["result"]["isError"], false);
    assert_eq!(answers[3]["result"]["content"][0]["text"], r#"{"name":"App"}"#);
    assert_eq!(
        client.requests(),
        [
            AutomationRequest::ListCommands,
            AutomationRequest::ListStates,
            AutomationRequest::ListCommands,
            AutomationRequest::RunCommand { command: "file.open-project-solution".to_owned(), arguments: BTreeMap::from([("path".to_owned(), solution_path)]) },
            AutomationRequest::ReadState { state: "workspace.solution".to_owned(), start: None, count: None },
        ]
    );
}

#[test]
fn serve_mcp_when_a_path_is_outside_every_accessible_folder_should_answer_an_error_result_and_not_run_the_command() {
    // Arrange
    let allowed_folder = TempDir::new().expect("a temporary folder can be created");
    let outside_folder = TempDir::new().expect("a temporary folder can be created");
    let client = FakeAutomationClient::default();
    client.push_response(Ok(AutomationResponse::Commands {
        commands: vec![CommandDescription {
            id: "file.open".to_owned(),
            label: "File...".to_owned(),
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
    client.push_response(Ok(AutomationResponse::State { state: "workspace.solution".to_owned(), value: Value::Null }));
    let input = json!({ "jsonrpc": "2.0", "id": 9, "method": "tools/call", "params": { "name": "command_file_open", "arguments": { "path": outside_folder.path().join("secret.txt").to_string_lossy() } } }).to_string();
    let mut output = Vec::new();

    // Act
    let result = serve_mcp(input.as_bytes(), &mut output, &client, slice::from_ref(&allowed_folder.path().to_path_buf()));

    // Assert
    assert!(matches!(result, Ok(())), "unexpected result: {result:?}");
    let answer: Value = serde_json::from_slice(&output).expect("the answer is one JSON message");
    assert_eq!(answer["result"]["isError"], true);
    assert!(!client.requests().iter().any(|request| matches!(request, AutomationRequest::RunCommand { .. })), "the command must not run");
}

#[test]
fn serve_mcp_when_input_is_empty_should_return_without_writing() {
    // Arrange
    let client = FakeAutomationClient::default();
    let mut output = Vec::new();

    // Act
    let result = serve_mcp(&b""[..], &mut output, &client, &[]);

    // Assert
    assert!(matches!(result, Ok(())), "unexpected result: {result:?}");
    assert_eq!(output, Vec::<u8>::new());
}

#[test]
fn serve_mcp_when_input_fails_should_return_read_failed() {
    // Arrange
    let client = FakeAutomationClient::default();
    let mut output = Vec::new();

    // Act
    let result = serve_mcp(BufReader::new(FakeBrokenStream), &mut output, &client, &[]);

    // Assert
    assert!(matches!(result, Err(McpServerError::ReadFailed { .. })), "unexpected result: {result:?}");
}

#[test]
fn serve_mcp_when_output_fails_should_return_write_failed() {
    // Arrange
    let client = FakeAutomationClient::default();

    // Act
    let result = serve_mcp(&br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#[..], FakeBrokenStream, &client, &[]);

    // Assert
    assert!(matches!(result, Err(McpServerError::WriteFailed { .. })), "unexpected result: {result:?}");
}
