//! Unit tests for [`CommandRegistry`].

use crate::{Command, CommandError, CommandId, CommandRegistry};

#[test]
fn register_when_id_is_new_should_make_the_command_available_by_id() {
    // Arrange
    let mut registry = CommandRegistry::default();

    // Act
    let result = registry.register(Command::new(CommandId::new("file.exit"), "Exit"));

    // Assert
    assert_eq!(result, Ok(()));
    assert_eq!(registry.get(CommandId::new("file.exit")).map(|command| command.label), Some("Exit"));
    assert_eq!(registry.length(), 1);
}

#[test]
fn register_when_id_is_taken_should_fail_and_keep_the_first_command() {
    // Arrange
    let mut registry = CommandRegistry::default();
    registry.register(Command::new(CommandId::new("file.exit"), "Exit")).expect("the first registration succeeds");

    // Act
    let result = registry.register(Command::new(CommandId::new("file.exit"), "Quit"));

    // Assert
    assert_eq!(result, Err(CommandError::DuplicateId { id: CommandId::new("file.exit") }));
    assert_eq!(registry.get(CommandId::new("file.exit")).map(|command| command.label), Some("Exit"));
}

#[test]
fn register_all_when_one_is_a_duplicate_should_keep_those_before_it() {
    // Arrange
    let mut registry = CommandRegistry::default();
    let commands = [Command::new(CommandId::new("a"), "A"), Command::new(CommandId::new("a"), "A again"), Command::new(CommandId::new("b"), "B")];

    // Act
    let result = registry.register_all(commands);

    // Assert
    assert!(matches!(result, Err(CommandError::DuplicateId { .. })), "unexpected result: {result:?}");
    assert_eq!(registry.length(), 1);
}

#[test]
fn get_when_id_is_unknown_should_return_none() {
    // Arrange
    let registry = CommandRegistry::default();

    // Act
    let command = registry.get(CommandId::new("unknown"));

    // Assert
    assert_eq!(command, None);
}

#[test]
fn commands_when_several_are_registered_should_return_each_once() {
    // Arrange
    let mut registry = CommandRegistry::default();
    registry.register_all([Command::new(CommandId::new("a"), "A"), Command::new(CommandId::new("b"), "B")]).expect("the ids are unique");

    // Act
    let mut ids: Vec<CommandId> = registry.commands().map(|command| command.id).collect();

    // Assert
    ids.sort();
    assert_eq!(ids, [CommandId::new("a"), CommandId::new("b")]);
}
