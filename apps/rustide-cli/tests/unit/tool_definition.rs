//! Unit tests for [`ToolDefinition`].

use rustide_automation::{
    AgentAccessDescription, ArgumentValues, CommandDescription, ParameterDescription, ParameterType, PermissionDescription, StateDescription,
};
use serde_json::{Map, json};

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
        agent_access: AgentAccessDescription::Harmless,
        result_note: None,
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
        agent_access: AgentAccessDescription::Harmless,
        result_note: None,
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
    let command = CommandDescription {
        id: "edit.find".to_owned(),
        label: "Find".to_owned(),
        shortcut: None,
        is_implemented: false,
        parameters: Vec::new(),
        agent_access: AgentAccessDescription::Harmless,
        result_note: None,
    };

    // Act
    let tool = ToolDefinition::from_command(&command).expect("the identifier is valid");

    // Assert
    assert!(tool.description.contains("not implemented"), "unexpected description: {}", tool.description);
}

#[test]
fn from_command_when_command_has_no_parameters_should_take_an_empty_object_and_require_nothing() {
    // Arrange
    let command = CommandDescription {
        id: "file.exit".to_owned(),
        label: "Exit".to_owned(),
        shortcut: None,
        is_implemented: true,
        parameters: Vec::new(),
        agent_access: AgentAccessDescription::Harmless,
        result_note: None,
    };

    // Act
    let tool = ToolDefinition::from_command(&command).expect("the identifier is valid");

    // Assert
    assert_eq!(tool.input_schema, json!({ "type": "object", "properties": {}, "additionalProperties": false }));
}

/// Covers ADR 0006, point 6: the tool says which permissions it needs, for which arguments, and whether they are on.
#[test]
fn from_command_when_the_command_needs_permissions_should_say_so_in_the_description() {
    // Arrange
    let permission = |is_on: bool, for_argument: Option<ArgumentValues>| PermissionDescription {
        name: "Discard Unsaved Work".to_owned(),
        description: "Loses what was not saved.".to_owned(),
        is_on,
        for_argument,
    };
    let dont_save = ArgumentValues { parameter: "answer".to_owned(), values: vec!["dont-save".to_owned()] };
    let cases = [
        ("off", vec![permission(false, None)], ["Discard Unsaved Work", "is off", "Only the user can turn"].as_slice()),
        ("on", vec![permission(true, None)], &["Discard Unsaved Work", "is on"]),
        ("for an argument", vec![permission(false, Some(dont_save))], &["Discard Unsaved Work", "is off", "answer", "dont-save", "Only the user can turn"]),
    ];

    for (case, permissions, expected) in cases {
        let command = CommandDescription {
            id: "test.reply".to_owned(),
            label: "Reply".to_owned(),
            shortcut: None,
            is_implemented: true,
            parameters: Vec::new(),
            agent_access: AgentAccessDescription::NeedsPermissions { permissions },
            result_note: None,
        };

        // Act
        let tool = ToolDefinition::from_command(&command).expect("the identifier is valid");

        // Assert
        assert!(expected.iter().all(|text| tool.description.contains(text)), "case: {case}, description: {}", tool.description);
    }
}

/// Covers QUESTION-062 and ADR 0006, point 6: what the command needs differs each time, so the tool says what it depends on.
#[test]
fn from_command_when_the_needs_depend_on_the_state_should_explain_that_in_the_description() {
    // Arrange
    let explanation = "Some answers need permissions; the state shell.question names them.";
    let command = CommandDescription {
        id: "window.answer-question".to_owned(),
        label: "Answer Question".to_owned(),
        shortcut: None,
        is_implemented: true,
        parameters: Vec::new(),
        agent_access: AgentAccessDescription::DependsOnState { explanation: explanation.to_owned() },
        result_note: None,
    };

    // Act
    let tool = ToolDefinition::from_command(&command).expect("the identifier is valid");

    // Assert
    assert!(tool.description.contains(explanation), "unexpected description: {}", tool.description);
}

/// Covers FILECMD-045: the tool of a command whose work goes on after it has returned says where its result is read.
#[test]
fn from_command_when_the_command_says_where_its_result_is_read_should_say_so_in_the_description() {
    // Arrange
    let note = "The state shell.documents tells what is saved.";
    let command = CommandDescription {
        id: "file.save".to_owned(),
        label: "Save".to_owned(),
        shortcut: None,
        is_implemented: true,
        parameters: Vec::new(),
        agent_access: AgentAccessDescription::Harmless,
        result_note: Some(note.to_owned()),
    };

    // Act
    let tool = ToolDefinition::from_command(&command).expect("the identifier is valid");

    // Assert
    assert!(tool.description.contains(note), "unexpected description: {}", tool.description);
}

/// Covers ADR 0006, points 6 and 7: the tool says that the command never runs for an agent, and does not speak of a permission that would change it.
#[test]
fn from_command_when_the_command_is_for_the_user_only_should_say_so_in_the_description() {
    // Arrange
    let command = CommandDescription {
        id: "options.enable-all".to_owned(),
        label: "Enable All".to_owned(),
        shortcut: None,
        is_implemented: true,
        parameters: Vec::new(),
        agent_access: AgentAccessDescription::UserOnly { reason: "Only the user can change what AI agents may do.".to_owned() },
        result_note: None,
    };

    // Act
    let tool = ToolDefinition::from_command(&command).expect("the identifier is valid");

    // Assert
    assert!(tool.description.contains("Only the user can change what AI agents may do."), "unexpected description: {}", tool.description);
    assert!(!tool.description.contains("permission"), "unexpected description: {}", tool.description);
}

#[test]
fn from_command_when_the_command_needs_no_permission_should_not_speak_of_any() {
    // Arrange
    let command = CommandDescription {
        id: "edit.find".to_owned(),
        label: "Find".to_owned(),
        shortcut: None,
        is_implemented: true,
        parameters: Vec::new(),
        agent_access: AgentAccessDescription::Harmless,
        result_note: None,
    };

    // Act
    let tool = ToolDefinition::from_command(&command).expect("the identifier is valid");

    // Assert
    let speaks_of_limits = ["permission", "Only the user"].iter().any(|text| tool.description.contains(text));
    assert!(!speaks_of_limits, "unexpected description: {}", tool.description);
}

#[test]
fn from_command_when_id_cannot_be_a_tool_name_should_return_none() {
    // Arrange
    let command = CommandDescription {
        id: "File.Exit".to_owned(),
        label: "Exit".to_owned(),
        shortcut: None,
        is_implemented: true,
        parameters: Vec::new(),
        agent_access: AgentAccessDescription::Harmless,
        result_note: None,
    };

    // Act
    let tool = ToolDefinition::from_command(&command);

    // Assert
    assert_eq!(tool, None);
}

#[test]
fn from_state_when_called_should_take_no_arguments_and_describe_the_state() {
    // Arrange
    let state = StateDescription { id: "solution-explorer.tree".to_owned(), description: "The rows of the Solution Explorer tree.".to_owned(), is_long: false };

    // Act
    let tool = ToolDefinition::from_state(&state).expect("the identifier is valid");

    // Assert
    assert_eq!(tool.name, "state_solution-explorer_tree");
    assert!(tool.description.contains("The rows of the Solution Explorer tree."), "unexpected description: {}", tool.description);
    assert_eq!(tool.input_schema, json!({ "type": "object", "properties": {}, "additionalProperties": false }));
}

/// Covers LONGSTATE-040 and LONGSTATE-041.
#[test]
fn from_state_when_the_state_is_long_should_take_an_optional_start_and_count_and_say_how_many_items_it_returns() {
    // Arrange
    let state = StateDescription { id: "solution-explorer.tree".to_owned(), description: "The rows of the tree.".to_owned(), is_long: true };

    // Act
    let tool = ToolDefinition::from_state(&state).expect("the identifier is valid");

    // Assert
    let schema = &tool.input_schema;
    assert_eq!((&schema["type"], &schema["additionalProperties"]), (&json!("object"), &json!(false)), "schema: {schema}");
    assert_eq!(schema["properties"].as_object().map(Map::len), Some(2), "only start and count: {schema}");
    for argument in ["start", "count"] {
        let property = &schema["properties"][argument];
        assert_eq!(property["type"], json!(["integer", "string"]), "{argument}: a JSON number or text, schema: {schema}");
        assert_eq!(property["minimum"], json!(0), "{argument}: {schema}");
        assert!(property["description"].as_str().is_some_and(|description| !description.is_empty()), "{argument}: {schema}");
    }
    assert_eq!(schema.get("required"), None, "both can be left out: {schema}");
    assert_eq!(tool.name, "state_solution-explorer_tree");
    let description = tool.description.replace(',', "");
    for part in ["The rows of the tree.", "200", "1000"] {
        assert!(description.contains(part), "{part} is missing: {description}");
    }
}

#[test]
fn from_state_when_id_cannot_be_a_tool_name_should_return_none() {
    // Arrange
    let state = StateDescription { id: "tree view".to_owned(), description: "A tree.".to_owned(), is_long: false };

    // Act
    let tool = ToolDefinition::from_state(&state);

    // Assert
    assert_eq!(tool, None);
}

#[test]
fn to_json_when_called_should_hold_name_description_and_input_schema() {
    // Arrange
    let state = StateDescription { id: "workspace.solution".to_owned(), description: "The open solution.".to_owned(), is_long: false };
    let tool = ToolDefinition::from_state(&state).expect("the identifier is valid");

    // Act
    let json = tool.to_json();

    // Assert
    assert_eq!(json, json!({ "name": tool.name, "description": tool.description, "inputSchema": tool.input_schema }));
}
