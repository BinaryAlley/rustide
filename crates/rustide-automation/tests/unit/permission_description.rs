//! Unit tests for [`PermissionDescription`].

use proptest::{collection, option, prelude::*};

use crate::{ArgumentValues, PermissionDescription};

/// Covers ADR 0006, point 6.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let for_argument = Some(ArgumentValues { parameter: "answer".to_owned(), values: vec!["dont-save".to_owned()] });
    let permission = PermissionDescription { name: "Discard Unsaved Work".to_owned(), description: "Loses changes.".to_owned(), is_on: false, for_argument };

    // Act
    let json = serde_json::to_string(&permission).expect("a permission always serializes");

    // Assert
    let expected = r#"{"name":"Discard Unsaved Work","description":"Loses changes.","isOn":false,"forArgument":{"parameter":"answer","values":["dont-save"]}}"#;
    assert_eq!(json, expected);
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<PermissionDescription>(r#"{"name":"Commit","description":"","isOn":false,"forArgument":null,"extra":true}"#);

    // Assert
    let error = result.expect_err("a permission with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

proptest! {
    #[test]
    fn deserialize_when_given_a_serialized_permission_should_return_the_same_permission(
        name in "\\PC{0,32}",
        description in "\\PC{0,64}",
        is_on in any::<bool>(),
        for_argument in option::of(("\\PC{0,16}", collection::vec("\\PC{0,16}", 0..=4))),
    ) {
        // Arrange
        let for_argument = for_argument.map(|(parameter, values)| ArgumentValues { parameter, values });
        let permission = PermissionDescription { name, description, is_on, for_argument };
        let json = serde_json::to_string(&permission).expect("a permission always serializes");

        // Act
        let round_tripped: PermissionDescription = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, permission);
    }
}
