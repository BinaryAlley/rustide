//! Unit tests for the editor's command table.

use std::collections::HashSet;

use gpui::TestAppContext;
use rustide_commands::CommandAvailability;

use crate::editor_commands::{EDITOR_COMMANDS, KEY_CONTEXT, editor_commands, target_editor};

#[test]
fn editor_commands_when_listed_should_have_unique_ids_and_work_only_in_the_editor() {
    // Act
    let commands = editor_commands();

    // Assert
    let ids: HashSet<_> = commands.iter().map(|(command, _)| command.id).collect();
    assert_eq!(ids.len(), commands.len(), "every id is unique");
    assert!(commands.iter().all(|(command, _)| command.shortcut_context == Some(KEY_CONTEXT)));
    assert!(
        commands
            .iter()
            .all(|(command, _)| command.parameters.iter().any(|parameter| parameter.name == "path")
                || command.availability == CommandAvailability::NotImplemented)
    );
    assert_eq!(commands.len(), EDITOR_COMMANDS.len() + 2);
}

#[test]
fn editor_commands_when_an_action_needs_language_knowledge_should_say_it_is_not_implemented() {
    // Act
    let commands = editor_commands();

    // Assert
    let not_implemented: Vec<&str> = commands.iter().filter(|(_, action)| action.is_none()).map(|(command, _)| command.id.as_str()).collect();
    assert_eq!(not_implemented, ["edit.collapse-to-definitions"], "EDITOR-075 and AGENTS.md rule 30");
}

#[test]
fn target_editor_when_nothing_is_open_should_say_why() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let active = context.read(|app| target_editor(None, app).map(|_| ()));
    let named = context.read(|app| target_editor(Some("C:/missing.cs"), app).map(|_| ()));

    // Assert
    assert_eq!(active, Err("No document is open.".to_owned()));
    assert_eq!(named, Err("C:/missing.cs is not open.".to_owned()));
}
