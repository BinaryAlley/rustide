//! Unit tests for [`VersionName`].

use crate::VersionName;

#[test]
fn from_when_given_a_plain_text_should_use_it_for_both_names() {
    // Act
    let name = VersionName::from("a1b2c3d4");

    // Assert
    assert_eq!((name.shown().as_ref(), name.in_state().as_ref()), ("a1b2c3d4", "a1b2c3d4"));
}

#[test]
fn new_when_given_two_names_should_keep_both() {
    // Act
    let name = VersionName::new("Index", "staged");

    // Assert
    assert_eq!((name.shown().as_ref(), name.in_state().as_ref()), ("Index", "staged"));
}
