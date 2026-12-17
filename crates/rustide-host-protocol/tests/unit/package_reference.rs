//! Unit tests for [`PackageReference`].

use proptest::{option, prelude::*};

use crate::PackageReference;

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let reference = PackageReference { name: "Sample.Package".to_owned(), version: Some("1.2.3".to_owned()) };

    // Act
    let json = serde_json::to_string(&reference).expect("a package reference always serializes");

    // Assert
    assert_eq!(json, r#"{"name":"Sample.Package","version":"1.2.3"}"#);
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<PackageReference>(r#"{"name":"a","version":null,"extra":1}"#);

    // Assert
    let error = result.expect_err("a package reference with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_reference_should_return_the_same_reference(name in "\\PC{0,32}", version in option::of("\\PC{0,16}")) {
        // Arrange
        let reference = PackageReference { name, version };
        let json = serde_json::to_string(&reference).expect("a package reference always serializes");

        // Act
        let round_tripped: PackageReference = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, reference);
    }
}
