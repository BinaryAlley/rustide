//! Unit tests for [`Command`].

use crate::{Command, CommandArguments, CommandAvailability, CommandError, CommandId, CommandParameter, ParameterKind};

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
