//! Unit tests for [`ToolName`].

use crate::tool_name::ToolName;

#[test]
fn to_name_when_called_should_prefix_the_kind_and_replace_dots_with_underscores() {
    // Arrange
    let cases = [
        ("command", ToolName::Command { command_id: "file.open-project-solution".to_owned() }, "command_file_open-project-solution"),
        ("state", ToolName::State { state_id: "solution-explorer.tree".to_owned() }, "state_solution-explorer_tree"),
    ];

    for (case, tool, expected) in cases {
        // Act
        let name = tool.to_name();

        // Assert
        assert_eq!(name, expected, "case: {case}");
    }
}

#[test]
fn parse_when_given_a_generated_name_should_return_the_same_tool() {
    // Arrange
    let tools = [
        ToolName::for_command("file.open-project-solution").expect("the identifier is valid"),
        ToolName::for_command("view.solution-explorer2").expect("the identifier is valid"),
        ToolName::for_state("workspace.solution").expect("the identifier is valid"),
        ToolName::for_state("menu").expect("the identifier is valid"),
    ];

    for tool in tools {
        // Act
        let parsed = ToolName::parse(&tool.to_name());

        // Assert
        assert_eq!(parsed.as_ref(), Some(&tool), "case: {tool:?}");
    }
}

#[test]
fn parse_when_name_is_not_a_tool_name_should_return_none() {
    // Arrange
    let cases = [
        ("empty", ""),
        ("no prefix", "file_exit"),
        ("prefix only", "command_"),
        ("state prefix only", "state_"),
        ("uppercase", "command_File_exit"),
        ("dot in the name", "command_file.exit"),
        ("space", "state_solution explorer"),
        ("non-ASCII letter", "command_fil\u{e9}_exit"),
        ("prefix without underscore", "commandfile_exit"),
    ];

    for (case, name) in cases {
        // Act
        let parsed = ToolName::parse(name);

        // Assert
        assert_eq!(parsed, None, "case: {case}");
    }
}

#[test]
fn for_command_when_id_has_a_character_ids_may_not_have_should_return_none() {
    // Arrange
    let cases = [("empty", ""), ("underscore", "file.open_file"), ("uppercase", "File.exit"), ("slash", "file/exit")];

    for (case, id) in cases {
        // Act
        let tool = ToolName::for_command(id);

        // Assert
        assert_eq!(tool, None, "case: {case}");
    }
}

#[test]
fn for_state_when_id_has_a_character_ids_may_not_have_should_return_none() {
    // Act
    let tool = ToolName::for_state("workspace_solution");

    // Assert
    assert_eq!(tool, None);
}
