//! Unit tests for [`Utf16Offset`].

use proptest::prelude::*;

use crate::Utf16Offset;

#[test]
fn serialize_when_called_should_produce_a_bare_number() {
    // Act
    let json = serde_json::to_string(&Utf16Offset::new(42)).expect("an offset always serializes");

    // Assert
    assert_eq!(json, "42");
}

#[test]
fn deserialize_when_number_is_negative_should_fail() {
    // Act
    let result = serde_json::from_str::<Utf16Offset>("-1");

    // Assert
    result.expect_err("an offset is never negative");
}

#[test]
fn to_string_when_called_should_write_the_number() {
    // Act
    let text = Utf16Offset::new(7).to_string();

    // Assert
    assert_eq!(text, "7");
}

proptest! {
    #[test]
    fn get_when_created_from_a_value_should_return_it(units in 0..=u32::MAX) {
        // Act
        let returned = Utf16Offset::new(units).get();

        // Assert
        prop_assert_eq!(returned, units);
    }

    #[test]
    fn deserialize_when_given_serialized_offset_should_return_the_same_offset(units in 0..=u32::MAX) {
        // Arrange
        let offset = Utf16Offset::new(units);
        let json = serde_json::to_string(&offset).expect("an offset always serializes");

        // Act
        let round_tripped: Utf16Offset = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, offset);
    }
}
