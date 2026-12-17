//! Unit tests for [`NodeKey`].

use crate::NodeKey;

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
