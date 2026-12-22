//! Unit tests for registering the settings of the page Environment > General that belong to the shell itself.

use gpui::TestAppContext;
use rustide_commands::{CommandError, CommandId};

use crate::environment_settings::{TITLE_CASE_MENU_BAR, register_environment_settings};

/// Covers OPTENV-021 and OPTENV-023: the settings are registered once; a second time is refused with the name of the one that is there already.
#[test]
fn register_environment_settings_when_called_twice_should_refuse_the_second_time() {
    // Arrange
    let context = TestAppContext::single();
    let first = context.update(register_environment_settings);

    // Act
    let second = context.update(register_environment_settings);

    // Assert
    assert_eq!(first, Ok(()));
    assert_eq!(second, Err(CommandError::DuplicateId { id: CommandId::new(TITLE_CASE_MENU_BAR.name) }));
}
