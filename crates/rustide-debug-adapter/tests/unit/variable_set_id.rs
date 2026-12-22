//! Unit tests for [`VariableSetId`].

use proptest::prelude::*;

use crate::VariableSetId;

proptest! {
    #[test]
    fn from_reference_when_the_reference_is_not_zero_should_return_the_set_with_it(reference in 1..=u32::MAX) {
        // Act
        let set = VariableSetId::from_reference(reference);

        // Assert
        prop_assert_eq!(set.map(VariableSetId::get), Some(reference));
    }

    #[test]
    fn serialize_when_called_should_produce_the_bare_number_that_deserializes_to_the_same_set(reference in 1..=u32::MAX) {
        // Arrange
        let set = VariableSetId::from_reference(reference).expect("a reference that is not zero names a set");

        // Act
        let json = serde_json::to_string(&set).expect("a set always serializes");
        let read: VariableSetId = serde_json::from_str(&json).expect("a number that is not zero always deserializes");

        // Assert
        prop_assert_eq!(json, reference.to_string());
        prop_assert_eq!(read, set);
    }
}

/// The protocol writes zero where there are no variables.
#[test]
fn from_reference_when_the_reference_is_zero_should_return_none() {
    // Act
    let set = VariableSetId::from_reference(0);

    // Assert
    assert_eq!(set, None);
}

#[test]
fn deserialize_when_the_number_is_zero_should_fail() {
    // Act
    let result = serde_json::from_str::<VariableSetId>("0");

    // Assert
    assert!(result.is_err(), "unexpected set: {result:?}");
}
