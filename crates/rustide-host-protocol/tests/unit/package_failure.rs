//! Unit tests for [`PackageFailure`].

use proptest::{option, prelude::*, sample};
use serde_json::{Map, Value};

use crate::{PackageFailure, PackageSourceTrouble};

/// The fields that must be there and hold a value.
const REQUIRED_FIELDS: &[&str] = &["kind"];

/// Returns values of every shape, each with its JSON.
fn examples() -> Vec<(PackageFailure, &'static str)> {
    vec![
        (
            PackageFailure::NoSdk { requested_version: Some("12.0.100".to_owned()), global_json_path: Some("C:/Water/global.json".to_owned()) },
            r#"{"kind":"noSdk","requestedVersion":"12.0.100","globalJsonPath":"C:/Water/global.json"}"#,
        ),
        (
            PackageFailure::SdkBroughtAlong { global_json_path: "C:/Water/global.json".to_owned() },
            r#"{"kind":"sdkBroughtAlong","globalJsonPath":"C:/Water/global.json"}"#,
        ),
        (PackageFailure::UnknownSource, r#"{"kind":"unknownSource"}"#),
        (PackageFailure::NotMapped, r#"{"kind":"notMapped"}"#),
        (
            PackageFailure::Source { trouble: PackageSourceTrouble::TimedOut, message: "slow".to_owned() },
            r#"{"kind":"source","trouble":"timedOut","message":"slow"}"#,
        ),
        (
            PackageFailure::Source { trouble: PackageSourceTrouble::Unreachable, message: String::new() },
            r#"{"kind":"source","trouble":"unreachable","message":""}"#,
        ),
        (
            PackageFailure::Source { trouble: PackageSourceTrouble::NeedsSigningIn, message: String::new() },
            r#"{"kind":"source","trouble":"needsSigningIn","message":""}"#,
        ),
        (
            PackageFailure::Source { trouble: PackageSourceTrouble::NotOffered, message: String::new() },
            r#"{"kind":"source","trouble":"notOffered","message":""}"#,
        ),
        (
            PackageFailure::Source { trouble: PackageSourceTrouble::InvalidAnswer, message: String::new() },
            r#"{"kind":"source","trouble":"invalidAnswer","message":""}"#,
        ),
        (PackageFailure::Failed { message: "NU1101".to_owned() }, r#"{"kind":"failed","message":"NU1101"}"#),
    ]
}

/// Returns a strategy for values with any texts and numbers.
fn any_value() -> impl Strategy<Value = PackageFailure> {
    let trouble = sample::select(vec![PackageSourceTrouble::TimedOut, PackageSourceTrouble::Unreachable, PackageSourceTrouble::NeedsSigningIn]);
    prop_oneof![
        (option::of("\\PC{0,16}"), option::of("\\PC{0,32}"))
            .prop_map(|(requested_version, global_json_path)| PackageFailure::NoSdk { requested_version, global_json_path }),
        Just(PackageFailure::UnknownSource),
        (trouble, "\\PC{0,32}").prop_map(|(trouble, message)| PackageFailure::Source { trouble, message }),
        "\\PC{0,32}".prop_map(|message| PackageFailure::Failed { message }),
    ]
}

/// Covers NUGET-048, NUGET-049, NUGET-059 and NUGET-062: the fields in their order, and a field that may be `null` is always there.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    for (value, expected) in examples() {
        // Act
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<PackageFailure>(&json).expect("serialized output always deserializes"), value);
    }
}

/// Covers NUGET-048, NUGET-049, NUGET-059 and NUGET-062.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let (_, example) = examples().into_iter().next().expect("there is an example");
    let json = example.replacen('{', r#"{"extra":1,"#, 1);

    // Act
    let result = serde_json::from_str::<PackageFailure>(&json);

    // Assert
    let error = result.expect_err("a message with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers NUGET-048, NUGET-049, NUGET-059 and NUGET-062.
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
            let results = [without, with_null].map(|fields| serde_json::from_value::<PackageFailure>(Value::Object(fields)));

            // Assert
            assert!(removed.is_some(), "the example has no field {field}: {example}");
            assert!(results.iter().all(Result::is_err), "field: {field}, unexpected results: {results:?}");
        }
    }
}

proptest! {
    /// Covers NUGET-048, NUGET-049, NUGET-059 and NUGET-062.
    #[test]
    fn deserialize_when_given_a_serialized_value_should_return_the_same_value(value in any_value()) {
        // Arrange
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Act
        let round_tripped: PackageFailure = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, value);
    }
}
