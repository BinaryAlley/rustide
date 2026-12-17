//! Unit tests for [`ToolDefinition`].

use rustide_automation::{CommandDescription, ParameterDescription, ParameterType, StateDescription};
use serde_json::json;

use crate::tool_definition::ToolDefinition;

#[test]
fn from_command_when_command_has_parameters_should_give_one_string_property_each_and_require_the_required_ones() {
    // Arrange
    let command = CommandDescription {
        id: "file.open-project-solution".to_owned(),
        label: "Project/Solution...".to_owned(),
        shortcut: Some("Ctrl+Shift+O".to_owned()),
        is_implemented: true,
        parameters: vec![
            ParameterDescription {
                name: "path".to_owned(),
                description: "The solution file to open.".to_owned(),
                parameter_type: ParameterType::Path,
                is_required: true,
            },
            ParameterDescription {
                name: "mode".to_owned(),
                description: "How to open it.".to_owned(),
                parameter_type: ParameterType::Text,
                is_required: false,
            },
        ],
    };

    // Act
    let tool = ToolDefinition::from_command(&command).expect("the identifier is valid");

    // Assert
    let json = tool.to_json();
    assert_eq!(json["name"], "command_file_open-project-solution");
    assert_eq!(json["inputSchema"]["type"], "object");
    assert_eq!(json["inputSchema"]["additionalProperties"], false);
    assert_eq!(json["inputSchema"]["required"], json!(["path"]));
    assert_eq!(json["inputSchema"]["properties"]["path"]["type"], "string");
    assert_eq!(json["inputSchema"]["properties"]["mode"], json!({ "type": "string", "description": "How to open it." }));
    let path_description = json["inputSchema"]["properties"]["path"]["description"].as_str().expect("every property has a description");
    assert!(path_description.starts_with("The solution file to open."), "unexpected description: {path_description}");
    assert!(path_description.contains("absolute"), "a path parameter must say that it takes an absolute path: {path_description}");
}

#[test]
fn from_command_when_command_has_a_label_and_a_shortcut_should_describe_both() {
    // Arrange
    let command = CommandDescription {
        id: "file.exit".to_owned(),
        label: "Exit".to_owned(),
        shortcut: Some("Alt+F4".to_owned()),
        is_implemented: true,
        parameters: Vec::new(),
    };

    // Act
    let tool = ToolDefinition::from_command(&command).expect("the identifier is valid");

    // Assert
    assert!(tool.description.contains("Exit"), "unexpected description: {}", tool.description);
    assert!(tool.description.contains("Alt+F4"), "unexpected description: {}", tool.description);
    assert!(!tool.description.contains("not implemented"), "unexpected description: {}", tool.description);
}

#[test]
fn from_command_when_command_is_not_implemented_should_say_so() {
    // Arrange
    let command = CommandDescription { id: "edit.find".to_owned(), label: "Find".to_owned(), shortcut: None, is_implemented: false, parameters: Vec::new() };

    // Act
    let tool = ToolDefinition::from_command(&command).expect("the identifier is valid");

    // Assert
    assert!(tool.description.contains("not implemented"), "unexpected description: {}", tool.description);
}

#[test]
fn from_command_when_command_has_no_parameters_should_take_an_empty_object_and_require_nothing() {
    // Arrange
    let command = CommandDescription { id: "file.exit".to_owned(), label: "Exit".to_owned(), shortcut: None, is_implemented: true, parameters: Vec::new() };

    // Act
    let tool = ToolDefinition::from_command(&command).expect("the identifier is valid");

    // Assert
    assert_eq!(tool.input_schema, json!({ "type": "object", "properties": {}, "additionalProperties": false }));
}

#[test]
fn from_command_when_id_cannot_be_a_tool_name_should_return_none() {
    // Arrange
    let command = CommandDescription { id: "File.Exit".to_owned(), label: "Exit".to_owned(), shortcut: None, is_implemented: true, parameters: Vec::new() };

    // Act
    let tool = ToolDefinition::from_command(&command);

    // Assert
    assert_eq!(tool, None);
}

#[test]
fn from_state_when_called_should_take_no_arguments_and_describe_the_state() {
    // Arrange
    let state = StateDescription { id: "solution-explorer.tree".to_owned(), description: "The rows of the Solution Explorer tree.".to_owned() };

    // Act
    let tool = ToolDefinition::from_state(&state).expect("the identifier is valid");

    // Assert
    assert_eq!(tool.name, "state_solution-explorer_tree");
    assert!(tool.description.contains("The rows of the Solution Explorer tree."), "unexpected description: {}", tool.description);
    assert_eq!(tool.input_schema, json!({ "type": "object", "properties": {}, "additionalProperties": false }));
}

#[test]
fn from_state_when_id_cannot_be_a_tool_name_should_return_none() {
    // Arrange
    let state = StateDescription { id: "tree view".to_owned(), description: "A tree.".to_owned() };

    // Act
    let tool = ToolDefinition::from_state(&state);

    // Assert
    assert_eq!(tool, None);
}

#[test]
fn to_json_when_called_should_hold_name_description_and_input_schema() {
    // Arrange
    let state = StateDescription { id: "workspace.solution".to_owned(), description: "The open solution.".to_owned() };
    let tool = ToolDefinition::from_state(&state).expect("the identifier is valid");

    // Act
    let json = tool.to_json();

    // Assert
    assert_eq!(json, json!({ "name": tool.name, "description": tool.description, "inputSchema": tool.input_schema }));
}
