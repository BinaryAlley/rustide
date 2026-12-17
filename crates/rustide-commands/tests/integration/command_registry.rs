//! Integration tests for [`CommandRegistry`].

use rustide_commands::{Command, CommandAvailability, CommandId, CommandRegistry, MenuItem};

#[test]
fn get_when_menu_commands_are_registered_should_resolve_every_menu_row() {
    // Arrange
    let mut registry = CommandRegistry::default();
    registry
        .register_all([
            Command::new(CommandId::new("open"), "Open").with_shortcut("Ctrl+O"),
            Command::new(CommandId::new("print"), "Print...").not_implemented(),
        ])
        .expect("the ids are unique");
    let menu = vec![MenuItem::Command(CommandId::new("open")), MenuItem::Separator, MenuItem::Command(CommandId::new("print"))];

    // Act
    let resolved: Vec<_> = MenuItem::command_ids(&menu).into_iter().map(|id| registry.get(id).map(|command| command.availability)).collect();

    // Assert
    assert_eq!(resolved, [Some(CommandAvailability::Available), Some(CommandAvailability::NotImplemented)]);
}
