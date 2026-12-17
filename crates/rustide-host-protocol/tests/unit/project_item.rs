//! Unit tests for [`ProjectItem`].

use proptest::{option, prelude::*};

use crate::ProjectItem;

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let item = ProjectItem {
        item_type: "Compile".to_owned(),
        path: "C:/Sample/Customer.cs".to_owned(),
        link: Some("Models/Customer.cs".to_owned()),
        dependent_upon: Some("Customer.tt".to_owned()),
    };

    // Act
    let json = serde_json::to_string(&item).expect("an item always serializes");

    // Assert
    assert_eq!(json, r#"{"itemType":"Compile","path":"C:/Sample/Customer.cs","link":"Models/Customer.cs","dependentUpon":"Customer.tt"}"#);
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<ProjectItem>(r#"{"itemType":"None","path":"a","link":null,"dependentUpon":null,"extra":1}"#);

    // Assert
    let error = result.expect_err("an item with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_item_should_return_the_same_item(
        item_type in "\\PC{0,16}",
        path in "\\PC{0,32}",
        link in option::of("\\PC{0,32}"),
        dependent_upon in option::of("\\PC{0,32}"),
    ) {
        // Arrange
        let item = ProjectItem { item_type, path, link, dependent_upon };
        let json = serde_json::to_string(&item).expect("an item always serializes");

        // Act
        let round_tripped: ProjectItem = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, item);
    }
}
