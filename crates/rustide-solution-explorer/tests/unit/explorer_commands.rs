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

/// Covers SESEARCH-070 to SESEARCH-073 and SESEARCH-080: searching works, and its two options say that they do not yet.
#[test]
fn explorer_commands_when_called_should_leave_only_the_two_search_options_not_implemented_among_the_search_commands() {
    // Arrange
    let cases = [
        ("solution-explorer.search", true),
        ("solution-explorer.search-for", true),
        ("solution-explorer.clear-search", true),
        ("solution-explorer.search-options", true),
        ("solution-explorer.close-search-options", true),
        ("solution-explorer.search-within-file-contents", false),
        ("solution-explorer.search-within-external-items", false),
    ];
    let commands = explorer_commands();

    for (id, expected) in cases {
        // Act
        let availability = commands.iter().find(|command| command.id.as_str() == id).map(|command| command.availability == CommandAvailability::Available);

        // Assert
        assert_eq!(availability, Some(expected), "{id}");
    }
}
