//! Unit tests for [`CallFrameId`].

use proptest::prelude::*;

use crate::CallFrameId;

#[test]
fn serialize_when_called_should_produce_a_bare_number() {
    // Act
    let json = serde_json::to_string(&CallFrameId::new(42)).expect("a frame id always serializes");

    // Assert
    assert_eq!(json, "42");
}

proptest! {
    #[test]
    fn get_when_created_from_a_value_should_return_it(value in i64::MIN..=i64::MAX) {
        // Act
        let returned = CallFrameId::new(value).get();

        // Assert
        prop_assert_eq!(returned, value);
    }

    #[test]
    fn deserialize_when_given_serialized_id_should_return_the_same_id(value in i64::MIN..=i64::MAX) {
        // Arrange
        let json = serde_json::to_string(&CallFrameId::new(value)).expect("a frame id always serializes");

        // Act
        let round_tripped: CallFrameId = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, CallFrameId::new(value));
    }
}
