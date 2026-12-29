//! Unit tests for [`encoded_element_name`] and [`decoded_element_name`].

use proptest::prelude::*;

use super::{decoded_element_name, encoded_element_name};

/// Covers OPTNUGET-015: the names of elements as NuGet writes them.
#[test]
fn encoded_element_name_when_a_character_is_not_allowed_should_write_its_number() {
    let cases =
        [("Own", "Own"), ("My Feed", "My_x0020_Feed"), ("nuget.org", "nuget.org"), ("1st", "_x0031_st"), ("a/b", "a_x002F_b"), ("_x0020_", "_x005F_x0020_")];
    for (name, expected) in cases {
        // Act
        let encoded = encoded_element_name(name);

        // Assert
        assert_eq!(encoded, expected, "name: {name}");
    }
}

/// Covers OPTNUGET-015: what only looks like a number stays as it is.
#[test]
fn decoded_element_name_when_text_is_no_number_should_keep_it() {
    let cases = [("My_x0020_Feed", "My Feed"), ("My_x002_Feed", "My_x002_Feed"), ("_x+020_", "_x+020_"), ("_x", "_x"), ("", ""), ("ÄÖÜ_x0021_", "ÄÖÜ!")];
    for (name, expected) in cases {
        // Act
        let decoded = decoded_element_name(name);

        // Assert
        assert_eq!(decoded, expected, "name: {name}");
    }
}

proptest! {
    /// Covers OPTNUGET-015.
    #[test]
    fn decoded_element_name_when_given_an_encoded_name_should_return_the_name(name in "\\PC{0,24}") {
        // Act
        let decoded = decoded_element_name(&encoded_element_name(&name));

        // Assert
        prop_assert_eq!(decoded, name);
    }
}
