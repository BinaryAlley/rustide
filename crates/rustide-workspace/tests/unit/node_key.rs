//! Unit tests for [`NodeKey`].

use std::path::Path;

use crate::NodeKey;

/// Covers SETREE-002 and NEWPROJ-050: the key of a project is made of its path alone, so it can be found before a tree has it.
#[test]
fn of_project_when_two_projects_differ_should_tell_them_apart() {
    // Arrange
    let (first, second) = (Path::new("App/App.csproj"), Path::new("Library/App.csproj"));

    // Act
    let keys = (NodeKey::of_project(first), NodeKey::of_project(second));

    // Assert
    assert_eq!(keys.0, NodeKey::of_project(first));
    assert_ne!(keys.0, keys.1);
}

#[test]
fn from_when_text_is_a_key_text_should_give_back_the_same_key() {
    // Arrange
    let key = NodeKey::new("solution").child("project");

    // Act
    let parsed = NodeKey::from(key.as_str());

    // Assert
    assert_eq!(parsed, key);
    assert_eq!(parsed.to_string(), "solution/project");
}
