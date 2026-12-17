//! Unit tests for [`MenuItem`].

use crate::{CommandId, MenuItem};

#[test]
fn command_ids_when_menu_has_submenus_should_list_every_command_in_order() {
    // Arrange
    let items = vec![
        MenuItem::Submenu {
            label: "Open",
            items: vec![MenuItem::Command(CommandId::new("open.project")), MenuItem::Separator, MenuItem::Command(CommandId::new("open.file"))],
        },
        MenuItem::Separator,
        MenuItem::DisabledCommand(CommandId::new("paste")),
        MenuItem::Command(CommandId::new("exit")),
    ];

    // Act
    let ids = MenuItem::command_ids(&items);

    // Assert
    assert_eq!(ids, [CommandId::new("open.project"), CommandId::new("open.file"), CommandId::new("paste"), CommandId::new("exit")]);
}
