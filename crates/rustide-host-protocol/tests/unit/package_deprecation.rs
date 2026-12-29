//! Unit tests for [`PackageDeprecation`].

use proptest::{collection, option, prelude::*, sample};
use serde_json::{Map, Value};

use crate::{DeprecationReason, PackageAlternative, PackageDeprecation};

/// The fields that must be there and hold a value.
const REQUIRED_FIELDS: &[&str] = &["reasons"];

/// Returns values of every shape, each with its JSON.
fn examples() -> Vec<(PackageDeprecation, &'static str)> {
    vec![
        (
            PackageDeprecation {
                reasons: vec![DeprecationReason::Legacy, DeprecationReason::CriticalBugs, DeprecationReason::Other],
                message: Some("Use Lake.".to_owned()),
                alternative: Some(PackageAlternative { name: "Lake".to_owned(), version_range: Some("[2.0.0, )".to_owned()) }),
            },
            r#"{"reasons":["legacy","criticalBugs","other"],"message":"Use Lake.","alternative":{"name":"Lake","versionRange":"[2.0.0, )"}}"#,
        ),
        (PackageDeprecation { reasons: Vec::new(), message: None, alternative: None }, r#"{"reasons":[],"message":null,"alternative":null}"#),
    ]
}

/// Returns a strategy for values with any texts and numbers.
fn any_value() -> impl Strategy<Value = PackageDeprecation> {
    let reason = sample::select(vec![DeprecationReason::Legacy, DeprecationReason::CriticalBugs, DeprecationReason::Other]);
    let alternative = ("\\PC{0,32}", option::of("\\PC{0,16}")).prop_map(|(name, version_range)| PackageAlternative { name, version_range });
    (collection::vec(reason, 0..=4), option::of("\\PC{0,32}"), option::of(alternative)).prop_map(|(reasons, message, alternative)| PackageDeprecation {
        reasons,
        message,
        alternative,
    })
}

/// Covers NUGET-013: the fields in their order, and a field that may be `null` is always there.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    for (value, expected) in examples() {
        // Act
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<PackageDeprecation>(&json).expect("serialized output always deserializes"), value);
    }
}

/// Covers NUGET-013.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let (_, example) = examples().into_iter().next().expect("there is an example");
    let json = example.replacen('{', r#"{"extra":1,"#, 1);

    // Act
    let result = serde_json::from_str::<PackageDeprecation>(&json);

    // Assert
    let error = result.expect_err("a message with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers NUGET-013.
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
            let results = [without, with_null].map(|fields| serde_json::from_value::<PackageDeprecation>(Value::Object(fields)));

            // Assert
            assert!(removed.is_some(), "the example has no field {field}: {example}");
            assert!(results.iter().all(Result::is_err), "field: {field}, unexpected results: {results:?}");
        }
    }
}

proptest! {
    /// Covers NUGET-013.
    #[test]
    fn deserialize_when_given_a_serialized_value_should_return_the_same_value(value in any_value()) {
        // Arrange
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Act
        let round_tripped: PackageDeprecation = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, value);
    }
}
