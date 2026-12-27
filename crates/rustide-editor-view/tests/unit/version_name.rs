//! Unit tests for [`VersionName`].

use crate::VersionName;

#[test]
fn from_when_given_a_plain_text_should_use_it_for_both_names() {
    // Act
    let name = VersionName::from("a1b2c3d4");

    // Assert
    assert_eq!((name.shown().as_ref(), name.in_state().as_ref(), name.is_told_at_left()), ("a1b2c3d4", "a1b2c3d4", false));
}

#[test]
fn told_at_left_when_called_should_keep_both_names() {
    // Arrange
    let name = VersionName::new("Staged", "staged");

    // Act
    let told = name.told_at_left();

    // Assert
    assert_eq!((told.shown().as_ref(), told.in_state().as_ref(), told.is_told_at_left()), ("Staged", "staged", true));
}
