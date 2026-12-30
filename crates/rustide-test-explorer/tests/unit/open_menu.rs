//! Unit tests for [`OpenMenu`].

use rustide_commands::{CommandId, MenuItem};

use super::OpenMenu;

/// Returns the identifier of the command that the first row of `rows` runs.
fn first_command(rows: &[MenuItem]) -> Option<CommandId> {
    match rows.first()? {
        MenuItem::Command(id) | MenuItem::DisabledCommand(id) => Some(*id),
        MenuItem::CommandRow(row) => Some(row.command),
        MenuItem::Submenu { .. } | MenuItem::EmptySubmenu { .. } | MenuItem::Separator => None,
    }
}

/// Covers TESTEXP-112: each menu has a name of its own in the window's state.
#[test]
fn name_when_called_should_name_each_menu() {
    // Arrange
    let menus = [OpenMenu::Run, OpenMenu::Playlist, OpenMenu::Options, OpenMenu::Context { is_for_group: false }, OpenMenu::Context { is_for_group: true }];

    // Act
    let names = menus.map(OpenMenu::name);

    // Assert
    assert_eq!(names, ["run", "playlist", "options", "context", "context"]);
}

/// Covers TESTEXP-030, TESTEXP-060 and TESTEXP-070: each menu has its own rows, and the context menu of a group has three more than that of a test.
#[test]
fn rows_when_called_should_return_the_rows_of_the_menu() {
    // Act
    let (run, playlist, options) = (OpenMenu::Run.rows(), OpenMenu::Playlist.rows(), OpenMenu::Options.rows());
    let (of_test, of_group) = (OpenMenu::Context { is_for_group: false }.rows(), OpenMenu::Context { is_for_group: true }.rows());

    // Assert
    assert_eq!(first_command(&run), Some(CommandId::new("test.run")));
    assert_eq!(first_command(&playlist), Some(CommandId::new("test.open-playlist-file")));
    assert_eq!(first_command(&options), None, "the first row of the options is a menu of its own");
    assert_eq!((run.len(), playlist.len(), options.len()), (14, 1, 8));
    assert_eq!((of_test.len(), of_group.len()), (10, 13));
}
