//! Unit tests for the Solution Explorer's commands.

use std::{collections::HashSet, path::Path};

use rustide_commands::{AgentAccess, CommandAvailability, PermissionNeed};
use rustide_user_interface::{DELETE_FILES, RENAME_AND_MOVE_FILES, RUN_PROGRAMS};

use crate::explorer_commands::{
    COLLAPSE_ALL, CONFIGURE_STARTUP_PROJECTS, build_solution_placeholder, command_id, configure_startup_projects_placeholder, explorer_commands,
    restore_packages_placeholder,
};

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

/// Covers SESEARCH-070 to SESEARCH-073, SESEARCH-080 and SETOOL-020: searching works, with its history and one of its options; the other says that it does not
/// yet.
#[test]
fn explorer_commands_when_called_should_leave_only_file_contents_not_implemented_among_the_search_commands() {
    // Arrange
    let cases = [
        ("solution-explorer.search", true),
        ("solution-explorer.search-for", true),
        ("solution-explorer.clear-search", true),
        ("solution-explorer.search-options", true),
        ("solution-explorer.close-search-options", true),
        ("solution-explorer.search-within-file-contents", false),
        ("solution-explorer.search-within-external-items", true),
        ("solution-explorer.back", true),
        ("solution-explorer.forward", true),
        ("solution-explorer.home", true),
    ];
    let commands = explorer_commands();

    for (id, expected) in cases {
        // Act
        let availability = commands.iter().find(|command| command.id.as_str() == id).map(|command| command.availability == CommandAvailability::Available);

        // Assert
        assert_eq!(availability, Some(expected), "{id}");
    }
}

/// Covers the icons of Back, Forward and Home (specs/solution-explorer/toolbar.md): the first two are those of the navigation history.
#[test]
fn explorer_commands_when_called_should_give_back_forward_and_home_icons_we_drew() {
    // Arrange
    let sources = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons/source");
    let cases = [("solution-explorer.back", "navigate-backward"), ("solution-explorer.forward", "navigate-forward"), ("solution-explorer.home", "home")];
    let commands = explorer_commands();

    for (id, expected) in cases {
        // Act
        let icon = commands.iter().find(|command| command.id.as_str() == id).and_then(|command| command.icon);

        // Assert
        assert_eq!(icon, Some(expected), "{id}");
        assert!(sources.join(format!("{expected}.pcraft")).is_file(), "{id}: {expected} was drawn");
    }
}

/// Covers BUILD-005, SECTX-006 and BUILDBASE-055: without a feature that builds, the row is there, and an agent is told the same permission as with one.
#[test]
fn build_solution_placeholder_when_called_should_look_and_be_limited_as_the_real_command() {
    // Act
    let command = build_solution_placeholder();

    // Assert
    assert_eq!(command.id.as_str(), "build.build-solution");
    assert_eq!((command.label, command.shortcut, command.icon), ("Build Solution", Some("F6"), Some("build")));
    assert_eq!(command.agent_access, AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]));
}

/// Covers RESTORE-022, RESTORE-041 and SECTX-010: without a feature that restores packages, the row is there, and an agent is told the same permission as with
/// one.
#[test]
fn restore_packages_placeholder_when_called_should_look_and_be_limited_as_the_real_command() {
    // Act
    let command = restore_packages_placeholder();

    // Assert
    assert_eq!((command.id.as_str(), command.label), ("packages.restore", "Restore NuGet Packages"));
    assert_eq!(command.agent_access, AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RUN_PROGRAMS)]));
}

/// Covers REFS-040: without a feature that starts programs, the row is there, and an agent is told the same as with one.
#[test]
fn configure_startup_projects_placeholder_when_called_should_look_as_the_real_command() {
    // Act
    let command = configure_startup_projects_placeholder();

    // Assert
    assert_eq!((command.id, command.label, command.icon), (CONFIGURE_STARTUP_PROJECTS, "Configure Startup Projects...", Some("gear")));
    assert_eq!(command.agent_access, AgentAccess::Harmless);
}

/// Covers FILEOP-213: stopping needs no permission, and the number is optional.
#[test]
fn explorer_commands_when_called_should_let_agents_stop_a_file_operation() {
    // Act
    let command = explorer_commands().into_iter().find(|command| command.id.as_str() == "solution-explorer.stop-file-operation");

    // Assert
    let command = command.expect("the command is listed");
    let parameters: Vec<(&str, bool)> = command.parameters.iter().map(|parameter| (parameter.name, parameter.is_required)).collect();
    assert_eq!((command.availability, command.agent_access), (CommandAvailability::Available, AgentAccess::Harmless));
    assert_eq!(parameters, [("number", false)]);
}

/// Covers REFS-023 and REFS-051: the commands for references work, with what agents need for each. What Remove needs depends on whether it removes a package.
#[test]
fn explorer_commands_when_called_should_have_the_commands_for_references() {
    // Arrange
    let harmless = ["add-project-reference", "select-reference", "toggle-reference", "search-references", "cancel-references"];

    // Act
    let commands = explorer_commands();

    // Assert
    let find = |suffix: &str| commands.iter().find(|command| command.id == command_id(suffix)).cloned();
    for suffix in harmless {
        let command = find(suffix).unwrap_or_else(|| commands[0].clone());
        assert_eq!((command.availability, command.agent_access), (CommandAvailability::Available, AgentAccess::Harmless), "case: {suffix}");
        assert_eq!(command.id, command_id(suffix), "case: {suffix}");
    }
    let confirm = find("confirm-references").map(|command| command.agent_access);
    assert!(matches!(confirm, Some(AgentAccess::DependsOnState { .. })), "{confirm:?}");
    let remove = find("remove").map(|command| (command.availability, command.agent_access, command.shortcut));
    let Some((CommandAvailability::Available, AgentAccess::DependsOnState { explanation }, Some("Del"))) = remove else { panic!("{remove:?}") };
    assert!(explanation.contains("packages.uninstall") && explanation.contains(DELETE_FILES.name), "{explanation}");
}

/// Covers FILEOP-200, FILEOP-201 and FILEOP-210: what works with stage 1 and what is still red, with the shortcuts that work everywhere.
#[test]
fn explorer_commands_when_called_should_have_the_commands_that_add_items() {
    // Arrange
    let cases = [
        ("solution-explorer.add-new-item", true, Some("Ctrl+Shift+A")),
        ("solution-explorer.set-new-item-name", true, None),
        ("solution-explorer.confirm-new-item", true, None),
        ("solution-explorer.cancel-new-item", true, None),
        ("solution-explorer.add-new-folder", true, None),
        ("solution-explorer.add-existing-item", true, Some("Shift+Alt+A")),
        ("solution-explorer.add-existing-item-as-link", true, None),
        ("solution-explorer.add-solution-folder", false, None),
        ("solution-explorer.add-class", false, Some("Shift+Alt+C")),
    ];

    // Act
    let commands = explorer_commands();

    // Assert
    let new_item = commands.iter().find(|command| command.id.as_str() == "solution-explorer.add-new-item");
    assert_eq!(new_item.map(|command| command.more_shortcuts), Some(&["Shift+F2"][..]));
    for (id, is_implemented, shortcut) in cases {
        let command = commands.iter().find(|command| command.id.as_str() == id);
        assert_eq!(command.map(|command| command.availability == CommandAvailability::Available), Some(is_implemented), "case: {id}");
        assert_eq!(command.and_then(|command| command.shortcut), shortcut, "case: {id}");
        assert_eq!(command.and_then(|command| command.shortcut_context), None, "case: {id}: works everywhere in the main window");
    }
}

/// Covers FILEOP-210: what a drop does are commands too, with a target, and only moving always needs a permission of an agent.
#[test]
fn explorer_commands_when_called_should_have_what_a_drop_does() {
    for (suffix, is_moving) in [("move-to", true), ("copy-to", false), ("link-to", false)] {
        // Act
        let command = explorer_commands().into_iter().find(|command| command.id == command_id(suffix));

        // Assert
        let command = command.expect("the command is listed");
        let parameters: Vec<(&str, bool)> = command.parameters.iter().map(|parameter| (parameter.name, parameter.is_required)).collect();
        assert_eq!((command.availability, command.shortcut), (CommandAvailability::Available, None), "{suffix}");
        assert_eq!(parameters, [("target", true), ("node", false), ("nodes", false), ("paths", false)], "{suffix}");
        let needs_moving = command.agent_access == AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&RENAME_AND_MOVE_FILES)]);
        assert_eq!((needs_moving, matches!(command.agent_access, AgentAccess::DependsOnState { .. })), (is_moving, !is_moving), "{suffix}");
    }
}

/// Covers FILEOP-210: Delete works, on one node or several, and an agent needs Delete Files for it.
#[test]
fn explorer_commands_when_called_should_have_delete_with_its_permission() {
    // Act
    let command = explorer_commands().into_iter().find(|command| command.id == command_id("delete"));

    // Assert
    let command = command.expect("the command is listed");
    let parameters: Vec<(&str, bool)> = command.parameters.iter().map(|parameter| (parameter.name, parameter.is_required)).collect();
    assert_eq!((command.id.as_str(), command.availability, command.shortcut), ("solution-explorer.delete", CommandAvailability::Available, Some("Del")));
    assert_eq!(command.agent_access, AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&DELETE_FILES)]));
    assert_eq!(parameters, [("node", false), ("nodes", false)]);
}
