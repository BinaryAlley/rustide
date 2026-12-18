//! Unit tests for [`CommandRegistry`].

use crate::{AgentPermission, Command, CommandError, CommandId, CommandRegistry};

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

/// Covers NOTDONE-005 and NOTDONE-006.
#[test]
fn is_implemented_when_commands_differ_in_availability_should_be_true_only_for_an_available_command() {
    // Arrange
    let mut registry = CommandRegistry::default();
    registry.register(Command::new(CommandId::new("file.exit"), "Exit")).expect("the id is new");
    registry.register(Command::new(CommandId::new("file.print"), "Print...").not_implemented()).expect("the id is new");
    let cases = [
        ("an available command", CommandId::new("file.exit"), true),
        ("a command registered as not implemented", CommandId::new("file.print"), false),
        ("a command that is not registered at all", CommandId::new("file.unregistered"), false),
    ];

    for (case, id, expected) in cases {
        // Act
        let is_implemented = registry.is_implemented(id);

        // Assert
        assert_eq!(is_implemented, expected, "case: {case}");
    }
}

/// Covers NOTDONE-005.
#[test]
fn is_implemented_when_an_unregistered_command_is_then_registered_as_available_should_turn_true() {
    // Arrange
    let mut registry = CommandRegistry::default();
    let id = CommandId::new("build.build-solution");
    let before = registry.is_implemented(id);
    registry.register(Command::new(id, "Build Solution")).expect("the id is new");

    // Act
    let after = registry.is_implemented(id);

    // Assert
    assert!(!before, "a command that is not registered counts as not implemented");
    assert!(after, "registering it as available removes the mark with no change to the control");
}

/// Covers ADR 0006, point 5: every feature adds its own permissions to the one list.
#[test]
fn add_permission_when_names_are_new_should_list_them_in_the_order_they_were_added() {
    // Arrange
    let mut registry = CommandRegistry::default();
    let run = AgentPermission { name: "Run Programs", description: "Runs code of the solution." };
    let commit = AgentPermission { name: "Commit", description: "Changes the history." };

    // Act
    let results = [registry.add_permission(run), registry.add_permission(commit)];

    // Assert
    assert_eq!(results, [Ok(()), Ok(())]);
    assert_eq!(registry.permissions(), [run, commit]);
}

/// Covers ADR 0006, point 5.
#[test]
fn add_permission_when_the_name_is_taken_should_fail_and_keep_the_first_one() {
    // Arrange
    let mut registry = CommandRegistry::default();
    let first = AgentPermission { name: "Commit", description: "Changes the history." };
    registry.add_permission(first).expect("the name is new");

    for description in ["Changes the history.", "Something else."] {
        // Act
        let result = registry.add_permission(AgentPermission { name: "Commit", description });

        // Assert
        assert_eq!(result, Err(CommandError::DuplicatePermission { name: "Commit" }), "description: {description}");
        assert!(result.is_err_and(|error| error.to_string().contains("Commit")));
    }
    assert_eq!(registry.permissions(), [first]);
}
