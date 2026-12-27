//! Unit tests for [`QuickActionNumber`].

use proptest::prelude::*;

use crate::QuickActionNumber;

/// Covers QUICKACT-023.
#[test]
fn serialize_when_called_should_produce_a_bare_number() {
    // Act
    let json = serde_json::to_string(&QuickActionNumber::new(42)).expect("an action number always serializes");

    // Assert
    assert_eq!(json, "42");
}

#[test]
fn to_string_when_called_should_write_the_number() {
    // Act
    let text = QuickActionNumber::new(7).to_string();

    // Assert
    assert_eq!(text, "7");
}

proptest! {
    #[test]
    fn get_when_created_from_a_value_should_return_it(value in 0..=u32::MAX) {
        // Act
        let returned = QuickActionNumber::new(value).get();

        // Assert
        prop_assert_eq!(returned, value);
    }
}
