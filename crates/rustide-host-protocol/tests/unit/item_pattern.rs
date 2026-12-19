//! Unit tests for [`ItemPattern`].

use proptest::{collection, prelude::*};

use crate::ItemPattern;

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let pattern =
        ItemPattern { item_type: "Compile".to_owned(), includes: vec!["**/*.cs".to_owned()], excludes: vec!["bin\\/**".to_owned(), "**/.*/**".to_owned()] };

    // Act
    let json = serde_json::to_string(&pattern).expect("a pattern always serializes");

    // Assert
    assert_eq!(json, r#"{"itemType":"Compile","includes":["**/*.cs"],"excludes":["bin\\/**","**/.*/**"]}"#);
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<ItemPattern>(r#"{"itemType":"None","includes":[],"excludes":[],"extra":1}"#);

    // Assert
    let error = result.expect_err("a pattern with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Act
    let result = serde_json::from_str::<ItemPattern>(r#"{"itemType":"None","includes":[]}"#);

    // Assert
    let error = result.expect_err("a pattern that does not say what it leaves out must be rejected");
    assert!(error.to_string().contains("excludes"), "unexpected error: {error}");
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_pattern_should_return_the_same_pattern(
        item_type in "\\PC{0,16}",
        includes in collection::vec("\\PC{0,16}", 0..=4),
        excludes in collection::vec("\\PC{0,16}", 0..=4),
    ) {
        // Arrange
        let pattern = ItemPattern { item_type, includes, excludes };
        let json = serde_json::to_string(&pattern).expect("a pattern always serializes");

        // Act
        let round_tripped: ItemPattern = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, pattern);
    }
}
