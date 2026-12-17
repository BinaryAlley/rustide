//! Unit tests for the Solution Explorer's commands.

use std::collections::HashSet;

use rustide_commands::CommandAvailability;

use crate::explorer_commands::{COLLAPSE_ALL, command_id, explorer_commands};

#[test]
fn explorer_commands_when_called_should_give_every_command_its_own_identifier_and_label() {
    // Act
    let commands = explorer_commands();

    // Assert
    let ids: HashSet<_> = commands.iter().map(|command| command.id).collect();
    assert_eq!(ids.len(), commands.len());
    assert!(commands.iter().all(|command| command.id.as_str().starts_with("solution-explorer.") && !command.label.is_empty()));
    assert!(commands.iter().any(|command| command.availability == CommandAvailability::Available));
}

#[test]
fn command_id_when_suffix_is_known_should_return_its_identifier_and_otherwise_unknown() {
    // Act
    let known = command_id("collapse-all");
    let unknown = command_id("no-such-command");

    // Assert
    assert_eq!(known, COLLAPSE_ALL);
    assert_eq!(unknown.as_str(), "solution-explorer.unknown");
}
