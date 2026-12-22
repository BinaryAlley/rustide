//! Unit tests for [`AdapterBreakpointId`].

use proptest::prelude::*;

use crate::AdapterBreakpointId;

proptest! {
    #[test]
    fn get_when_created_from_a_value_should_return_it(value in i64::MIN..=i64::MAX) {
        // Act
        let returned = AdapterBreakpointId::new(value).get();

        // Assert
        prop_assert_eq!(returned, value);
    }

    #[test]
    fn deserialize_when_given_a_bare_number_should_return_the_id_with_it(value in i64::MIN..=i64::MAX) {
        // Act
        let id: AdapterBreakpointId = serde_json::from_str(&value.to_string()).expect("a number always deserializes");

        // Assert
        prop_assert_eq!(id, AdapterBreakpointId::new(value));
    }
}
