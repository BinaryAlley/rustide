//! Unit tests for [`ToolWindowEditCommands`]. Its contract is tested in the integration test of the same name.

use std::rc::Rc;

use gpui::TestAppContext;
use rustide_commands::CommandId;

use crate::{SelectedKind, ToolWindowEditCommands, ToolWindowId};

/// The tool window under test.
const TOOL_WINDOW: ToolWindowId = ToolWindowId::new("answering");

/// Edit > Copy, which the tool window has a command for unless a project is selected.
const COPY: CommandId = CommandId::new("edit.copy");

/// Edit > Delete, for which its command depends on what is selected.
const DELETE: CommandId = CommandId::new("edit.delete");

/// The usual commands.
const USUAL: &[(CommandId, CommandId)] = &[(COPY, CommandId::new("test.copy")), (DELETE, CommandId::new("test.delete"))];

/// The commands for projects.
const OF_PROJECTS: &[(CommandId, CommandId)] = &[(DELETE, CommandId::new("test.remove"))];

/// Covers MENUBAR-030 and REFS-020: the commands for projects, which are also those for references to projects, replace the usual ones while
/// such are selected, if the tool window has such commands.
#[test]
fn of_tool_window_when_kinds_are_selected_should_have_the_commands_for_that_kind() {
    let usual = [Some("test.copy"), Some("test.delete")];
    let cases = [
        (Some(OF_PROJECTS), Some(SelectedKind::Project), [None, Some("test.remove")]),
        (Some(OF_PROJECTS), Some(SelectedKind::Reference), [None, Some("test.remove")]),
        (Some(OF_PROJECTS), Some(SelectedKind::File), usual),
        (Some(OF_PROJECTS), Some(SelectedKind::Other), usual),
        (Some(OF_PROJECTS), None, usual),
        (None, Some(SelectedKind::Project), usual),
    ];

    for (of_projects, kind, expected) in cases {
        // Arrange
        let context = TestAppContext::single();
        context.update(|app| {
            ToolWindowEditCommands::add_tool_window(app, TOOL_WINDOW, USUAL, of_projects);
            if let Some(selected) = kind {
                SelectedKind::add_tool_window(app, TOOL_WINDOW, Rc::new(move |_| selected));
            }
        });

        // Act
        let commands = context.read(|app| ToolWindowEditCommands::of_tool_window(app, TOOL_WINDOW));

        // Assert
        let answers = [COPY, DELETE].map(|asked| commands.command_for(asked).map(CommandId::as_str));
        assert_eq!(answers, expected, "case: {kind:?}, has commands for projects: {}", of_projects.is_some());
    }
}

#[test]
fn of_tool_window_when_the_tool_window_is_unknown_should_have_no_commands() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let commands = context.read(|app| ToolWindowEditCommands::of_tool_window(app, TOOL_WINDOW));

    // Assert
    assert_eq!([COPY, DELETE].map(|asked| commands.command_for(asked)), [None, None]);
}
