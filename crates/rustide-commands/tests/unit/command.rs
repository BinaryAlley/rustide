//! Unit tests for [`Command`].

use crate::{
    AgentAccess, AgentPermission, Command, CommandArguments, CommandAvailability, CommandError, CommandId, CommandParameter, ParameterKind, PermissionNeed,
};

#[test]
fn new_when_called_should_create_an_available_command_without_shortcut_or_icon() {
    // Act
    let command = Command::new(CommandId::new("file.exit"), "Exit");

    // Assert
    assert_eq!(command.availability, CommandAvailability::Available);
    assert_eq!((command.shortcut, command.icon), (None, None));
    assert_eq!(command.id.as_str(), "file.exit");
    assert_eq!(command.id.to_string(), "file.exit");
}

#[test]
fn builders_when_chained_should_set_each_property() {
    // Act
    let command = Command::new(CommandId::new("file.print"), "Print...").with_shortcut("Ctrl+P").with_icon("printer").not_implemented();

    // Assert
    assert_eq!(command.shortcut, Some("Ctrl+P"));
    assert_eq!(command.icon, Some("printer"));
    assert_eq!(command.availability, CommandAvailability::NotImplemented);
}

/// Covers NOTDONE-005: a command can do something with a certain argument already, and nothing without it.
#[test]
fn is_implemented_with_when_the_command_needs_an_argument_should_depend_on_it() {
    // Arrange
    let command = |change: fn(Command) -> Command| change(Command::new(CommandId::new("test.rename"), "Rename..."));
    let with_name = CommandArguments::default().with("newName", "Hamper");
    let with_other = CommandArguments::default().with("path", "Basket.cs");
    let cases = [
        ("available", command(|plain| plain), [true, true, true]),
        ("not implemented", command(Command::not_implemented), [false, false, false]),
        ("only with", command(|plain| plain.implemented_only_with("newName")), [false, true, false]),
    ];
    for (case, tested, expected) in cases {
        // Act
        let implemented = [CommandArguments::default(), with_name.clone(), with_other.clone()].map(|arguments| tested.is_implemented_with(&arguments));

        // Assert
        assert_eq!(implemented, expected, "case: {case}");
    }
}

/// Covers FILEOP-200: a command whose row in a submenu leaves out what the submenu says already has its whole name everywhere else.
#[test]
fn full_label_when_there_is_a_long_label_should_return_that_and_otherwise_the_label() {
    // Arrange
    let command = Command::new(CommandId::new("test.add-reference"), "Reference...");

    // Act
    let without = command.full_label();
    let with_one = command.with_long_label("Add Reference...").full_label();

    // Assert
    assert_eq!((without, with_one), ("Reference...", "Add Reference..."));
}

/// Covers FILECMD-045: a command whose work goes on after it has returned says where its result is read, and any other says nothing.
#[test]
fn with_result_note_when_called_should_say_where_the_result_is_read() {
    // Arrange
    let command = Command::new(CommandId::new("test.save"), "Save");

    // Act
    let with_one = command.clone().with_result_note("Read the state test.saves.");

    // Assert
    assert_eq!((command.result_note, with_one.result_note), (None, Some("Read the state test.saves.")));
}

/// Covers AGENTS.md rule 30 and DEBUGRUN-161: a command that does nothing yet can say why, and stays marked as not implemented.
#[test]
fn with_obstacle_when_called_should_say_why_the_command_does_nothing_yet() {
    // Arrange
    let command = Command::new(CommandId::new("test.detach"), "Detach").not_implemented();

    // Act
    let with_one = command.clone().with_obstacle("The debugger cannot do it.");

    // Assert
    assert_eq!((command.obstacle, with_one.obstacle), (None, Some("The debugger cannot do it.")));
    assert_eq!(with_one.availability, CommandAvailability::NotImplemented);
}

/// The parameters of the test command: a required path and an optional node.
const PARAMETERS: &[CommandParameter] = &[
    CommandParameter { name: "path", description: "The solution file.", kind: ParameterKind::Path, is_required: true },
    CommandParameter { name: "node", description: "The node key.", kind: ParameterKind::Text, is_required: false },
];

#[test]
fn check_arguments_when_arguments_fit_the_parameters_should_accept_them() {
    // Arrange
    let command = Command::new(CommandId::new("test.open"), "Open").with_parameters(PARAMETERS).with_shortcut_context("Tree");
    let cases = [CommandArguments::default().with("path", "/a.sln"), CommandArguments::default().with("path", "/a.sln").with("node", "key")];

    for arguments in cases {
        // Act
        let result = command.check_arguments(&arguments);

        // Assert
        assert_eq!(result, Ok(()), "case: {arguments:?}");
    }
    assert_eq!(command.shortcut_context, Some("Tree"));
}

#[test]
fn check_arguments_when_arguments_do_not_fit_should_name_the_problem() {
    // Arrange
    let command = Command::new(CommandId::new("test.open"), "Open").with_parameters(PARAMETERS);

    // Act
    let missing = command.check_arguments(&CommandArguments::default().with("node", "key"));
    let unknown = command.check_arguments(&CommandArguments::default().with("path", "/a.sln").with("color", "red"));

    // Assert
    assert_eq!(missing, Err(CommandError::MissingArgument { id: CommandId::new("test.open"), name: "path" }));
    assert_eq!(unknown, Err(CommandError::UnknownArgument { id: CommandId::new("test.open"), name: "color".to_owned() }));
    assert!(missing.is_err_and(|error| error.to_string().contains("path")));
}

/// Covers AGENTS.md rule 63: what only features give is checked like everything else.
#[test]
fn with_feature_parameters_when_called_should_let_the_command_take_them() {
    // Arrange
    const FROM_FEATURES: &[CommandParameter] = &[CommandParameter { name: "isApart", description: "Whether.", kind: ParameterKind::Text, is_required: false }];
    let command = Command::new(CommandId::new("test.open"), "Open").with_parameters(PARAMETERS);
    let arguments = CommandArguments::default().with("path", "/a.sln").with("isApart", "true");

    // Act
    let without = command.check_arguments(&arguments);
    let with = command.with_feature_parameters(FROM_FEATURES).check_arguments(&arguments);

    // Assert
    assert_eq!(without, Err(CommandError::UnknownArgument { id: CommandId::new("test.open"), name: "isApart".to_owned() }));
    assert_eq!(with, Ok(()));
}

/// Covers ADR 0006, points 2 and 7: a command is harmless unless it says otherwise.
#[test]
fn new_when_called_should_create_a_command_agents_may_run() {
    // Act
    let command = Command::new(CommandId::new("edit.find"), "Find");

    // Assert
    assert_eq!(command.agent_access, AgentAccess::Harmless);
}

/// Covers ADR 0006, points 2 and 7: a command that does two dangerous things names both permissions, and one for the user only names none.
#[test]
fn with_agent_access_when_called_should_keep_what_the_command_says() {
    // Arrange
    const COMMIT: AgentPermission = AgentPermission { name: "Commit", description: "Changes the history." };
    const PUSH: AgentPermission = AgentPermission { name: "Push", description: "Sends commits to others." };
    const COMMIT_AND_PUSH: AgentAccess = AgentAccess::NeedsPermissions(&[PermissionNeed::Always(&COMMIT), PermissionNeed::Always(&PUSH)]);

    for access in [COMMIT_AND_PUSH, AgentAccess::UserOnly { reason: "Only the user can do this." }, AgentAccess::Harmless] {
        // Act
        let command = Command::new(CommandId::new("test.command"), "Command").with_agent_access(access).not_implemented();

        // Assert
        assert_eq!(command.agent_access, access);
    }
}

/// Covers UNDOREDO-009 and MENUBAR-029: a command can have more shortcuts than the one its menu row shows.
#[test]
fn with_more_shortcuts_when_called_should_keep_the_shortcut_menus_show() {
    // Arrange
    let plain = Command::new(CommandId::new("edit.undo"), "Undo").with_shortcut("Ctrl+Z");

    // Act
    let command = plain.clone().with_more_shortcuts(&["Alt+Backspace"]);

    // Assert
    assert_eq!((plain.shortcut, plain.more_shortcuts), (Some("Ctrl+Z"), [].as_slice()));
    assert_eq!((command.shortcut, command.more_shortcuts), (Some("Ctrl+Z"), ["Alt+Backspace"].as_slice()));
}

/// Covers IMMEDIATE-036: the keys of the completion list work in the editor and in the Immediate window.
#[test]
fn with_further_context_when_called_should_keep_the_first_context() {
    // Act
    let command = Command::new(CommandId::new("test.next"), "Next").with_shortcut("Down Arrow").with_shortcut_context("Editor").with_further_context("Sheet");

    // Assert
    assert_eq!((command.shortcut_context, command.further_context), (Some("Editor"), Some("Sheet")));
}

/// Covers FINDFILES-021: a command says where its shortcut is meant for it first. It stays a shortcut for everywhere.
#[test]
fn with_preferred_context_when_called_should_not_limit_the_shortcut_to_it() {
    // Act
    let command = Command::new(CommandId::new("test.stop"), "Stop").with_shortcut("Ctrl+Break").with_preferred_context("Finder");

    // Assert
    assert_eq!((command.preferred_context, command.shortcut_context), (Some("Finder"), None));
}
