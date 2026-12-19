//! Integration tests for [`rustide_platform::break_key_name`].

use rustide_platform::break_key_name;

#[test]
fn break_key_name_when_called_should_name_one_key() {
    // Act
    let name = break_key_name();

    // Assert
    assert!(!name.is_empty() && !name.contains(['-', ' ']), "gpui would read more than one key from {name:?}");
}
