//! Unit tests for [`ProjectNumber`].

use crate::ProjectNumber;

#[test]
fn serialize_when_called_should_produce_a_bare_number() {
    // Act
    let json = serde_json::to_string(&ProjectNumber::new(42)).expect("a project number always serializes");

    // Assert
    assert_eq!(json, "42");
}

#[test]
fn to_string_when_called_should_write_the_number() {
    // Act
    let text = ProjectNumber::new(7).to_string();

    // Assert
    assert_eq!(text, "7");
}

#[test]
fn get_when_created_from_a_value_should_return_it() {
    // Act
    let returned = ProjectNumber::new(u32::MAX).get();

    // Assert
    assert_eq!(returned, u32::MAX);
}
