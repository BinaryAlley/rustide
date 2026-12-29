//! Unit tests for [`PackageLicense`].

use proptest::{option, prelude::*};
use serde_json::{Map, Value};

use crate::PackageLicense;

/// The fields that must be there and hold a value.
const REQUIRED_FIELDS: &[&str] = &["kind"];

/// Returns values of every shape, each with its JSON.
fn examples() -> Vec<(PackageLicense, &'static str)> {
    vec![
        (
            PackageLicense::Expression { expression: "MIT OR Apache-2.0".to_owned(), address: Some("https://a.example/mit".to_owned()) },
            r#"{"kind":"expression","expression":"MIT OR Apache-2.0","address":"https://a.example/mit"}"#,
        ),
        (PackageLicense::File { address: None }, r#"{"kind":"file","address":null}"#),
        (PackageLicense::Address { address: "https://a.example/license".to_owned() }, r#"{"kind":"address","address":"https://a.example/license"}"#),
    ]
}

/// Returns a strategy for values with any texts and numbers.
fn any_value() -> impl Strategy<Value = PackageLicense> {
    prop_oneof![
        ("\\PC{0,32}", option::of("\\PC{0,32}")).prop_map(|(expression, address)| PackageLicense::Expression { expression, address }),
        option::of("\\PC{0,32}").prop_map(|address| PackageLicense::File { address }),
        "\\PC{0,32}".prop_map(|address| PackageLicense::Address { address }),
    ]
}

/// Covers NUGET-026 and NUGET-033: the fields in their order, and a field that may be `null` is always there.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    for (value, expected) in examples() {
        // Act
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<PackageLicense>(&json).expect("serialized output always deserializes"), value);
    }
}

/// Covers NUGET-026 and NUGET-033.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let (_, example) = examples().into_iter().next().expect("there is an example");
    let json = example.replacen('{', r#"{"extra":1,"#, 1);

    // Act
    let result = serde_json::from_str::<PackageLicense>(&json);

    // Assert
    let error = result.expect_err("a message with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers NUGET-026 and NUGET-033.
#[test]
fn deserialize_when_a_required_field_is_missing_or_null_should_fail() {
    for (_, example) in examples() {
        for field in REQUIRED_FIELDS {
            // Arrange
            let mut without: Map<String, Value> = serde_json::from_str(example).expect("an example is an object");
            let mut with_null = without.clone();
            let removed = without.remove(*field);
            with_null.insert((*field).to_owned(), Value::Null);

            // Act
            let results = [without, with_null].map(|fields| serde_json::from_value::<PackageLicense>(Value::Object(fields)));

            // Assert
            assert!(removed.is_some(), "the example has no field {field}: {example}");
            assert!(results.iter().all(Result::is_err), "field: {field}, unexpected results: {results:?}");
        }
    }
}

proptest! {
    /// Covers NUGET-026 and NUGET-033.
    #[test]
    fn deserialize_when_given_a_serialized_value_should_return_the_same_value(value in any_value()) {
        // Arrange
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Act
        let round_tripped: PackageLicense = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, value);
    }
}
