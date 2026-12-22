//! Unit tests for [`DebuggedThreadId`].

use proptest::prelude::*;

use crate::DebuggedThreadId;

#[test]
fn serialize_when_called_should_produce_a_bare_number() {
    // Act
    let json = serde_json::to_string(&DebuggedThreadId::new(42)).expect("a thread id always serializes");

    // Assert
    assert_eq!(json, "42");
}

#[test]
fn to_string_when_called_should_write_the_number() {
    // Act
    let text = DebuggedThreadId::new(7).to_string();

    // Assert
    assert_eq!(text, "7");
}

proptest! {
    #[test]
    fn get_when_created_from_a_value_should_return_it(value in i64::MIN..=i64::MAX) {
        // Act
        let returned = DebuggedThreadId::new(value).get();

        // Assert
        prop_assert_eq!(returned, value);
    }

    #[test]
    fn deserialize_when_given_serialized_id_should_return_the_same_id(value in i64::MIN..=i64::MAX) {
        // Arrange
        let json = serde_json::to_string(&DebuggedThreadId::new(value)).expect("a thread id always serializes");

        // Act
        let round_tripped: DebuggedThreadId = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, DebuggedThreadId::new(value));
    }
}
