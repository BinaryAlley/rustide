//! Unit tests for [`DocumentChange`].

use proptest::prelude::*;

use crate::{DocumentChange, Utf16Offset};

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let change = DocumentChange { start: Utf16Offset::new(4), end: Utf16Offset::new(9), text: "é𝄞".to_owned() };

    // Act
    let json = serde_json::to_string(&change).expect("a change always serializes");

    // Assert
    assert_eq!(json, r#"{"start":4,"end":9,"text":"é𝄞"}"#);
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<DocumentChange>(r#"{"start":0,"end":0,"text":"","extra":1}"#);

    // Assert
    let error = result.expect_err("a change with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Act
    let result = serde_json::from_str::<DocumentChange>(r#"{"start":0,"text":""}"#);

    // Assert
    let error = result.expect_err("a change without its end must be rejected");
    assert!(error.to_string().contains("end"), "unexpected error: {error}");
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_change_should_return_the_same_change(start in 0..=u32::MAX, end in 0..=u32::MAX, text in "\\PC{0,64}") {
        // Arrange
        let change = DocumentChange { start: Utf16Offset::new(start), end: Utf16Offset::new(end), text };
        let json = serde_json::to_string(&change).expect("a change always serializes");

        // Act
        let round_tripped: DocumentChange = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, change);
    }
}
