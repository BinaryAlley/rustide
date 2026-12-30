//! Unit tests for [`ToolWindowEditCommands`]. Its contract is tested in the integration test of the same name.

use std::{cell::Cell, rc::Rc};

use gpui::TestAppContext;
use rustide_commands::{Command, CommandId};

use crate::{CommandDispatcher, CommandHandler, SelectedKind, ToolWindowEditCommands, ToolWindowId};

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

/// Covers FILEOP-008 and MENUBAR-030: of two commands for the same row the one that can run now runs, and the row is disabled while neither can.
#[test]
fn run_when_there_are_two_commands_should_run_the_first_that_is_enabled() {
    const EITHER: &[(CommandId, CommandId)] = &[(DELETE, CommandId::new("test.delete")), (DELETE, CommandId::new("test.remove"))];
    for (enabled, expected) in [([true, true], Some("test.delete")), ([false, true], Some("test.remove")), ([false, false], None)] {
        // Arrange
        let context = TestAppContext::single();
        let ran = Rc::new(Cell::new(None));
        context.update(|app| {
            for ((_, id), is_enabled) in EITHER.iter().copied().zip(enabled) {
                let recorded = Rc::clone(&ran);
                let run: CommandHandler = Rc::new(move |_, _| {
                    recorded.set(Some(id.as_str()));
                    Ok(())
                });
                CommandDispatcher::register(app, Command::new(id, "Take Away"), Some(run)).expect("the command is new");
                CommandDispatcher::set_enablement(app, id, Rc::new(move |_| is_enabled));
            }
            ToolWindowEditCommands::add_tool_window(app, TOOL_WINDOW, EITHER, None);
        });
        let commands = context.read(|app| ToolWindowEditCommands::of_tool_window(app, TOOL_WINDOW));

        // Act
        let (is_enabled, outcome) = context.update(|app| (commands.is_enabled(DELETE, app), commands.run(DELETE, app)));

        // Assert
        assert_eq!((is_enabled, outcome.is_ok(), ran.get()), (expected.is_some(), expected.is_some(), expected), "{enabled:?}");
    }
}
