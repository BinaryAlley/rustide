//! Unit tests for [`ReadPackageIconResponse`].

use proptest::{prelude::*, sample};
use serde_json::{Map, Value};

use crate::{PackageFailure, PackageIconFormat, ReadPackageIconOutcome, ReadPackageIconResponse, RequestId};

/// The fields that must be there and hold a value.
const REQUIRED_FIELDS: &[&str] = &["requestId", "outcome"];

/// Returns values of every shape, each with its JSON.
fn examples() -> Vec<(ReadPackageIconResponse, &'static str)> {
    vec![
        (
            ReadPackageIconResponse {
                request_id: RequestId::new(3),
                outcome: ReadPackageIconOutcome::Read { format: PackageIconFormat::Png, content: "iVBORw0KGgo=".to_owned() },
            },
            r#"{"requestId":3,"outcome":{"kind":"read","format":"png","content":"iVBORw0KGgo="}}"#,
        ),
        (
            ReadPackageIconResponse {
                request_id: RequestId::new(3),
                outcome: ReadPackageIconOutcome::Read { format: PackageIconFormat::Jpeg, content: "/9j/".to_owned() },
            },
            r#"{"requestId":3,"outcome":{"kind":"read","format":"jpeg","content":"/9j/"}}"#,
        ),
        (
            ReadPackageIconResponse { request_id: RequestId::new(3), outcome: ReadPackageIconOutcome::Missing },
            r#"{"requestId":3,"outcome":{"kind":"missing"}}"#,
        ),
        (
            ReadPackageIconResponse { request_id: RequestId::new(3), outcome: ReadPackageIconOutcome::Cancelled },
            r#"{"requestId":3,"outcome":{"kind":"cancelled"}}"#,
        ),
        (
            ReadPackageIconResponse { request_id: RequestId::new(3), outcome: ReadPackageIconOutcome::Failed { failure: PackageFailure::UnknownSource } },
            r#"{"requestId":3,"outcome":{"kind":"failed","failure":{"kind":"unknownSource"}}}"#,
        ),
    ]
}

/// Returns a strategy for values with any texts and numbers.
fn any_value() -> impl Strategy<Value = ReadPackageIconResponse> {
    (0..=u64::MAX, sample::select(vec![PackageIconFormat::Png, PackageIconFormat::Jpeg]), "[A-Za-z0-9+/]{0,64}").prop_map(|(request_id, format, content)| {
        ReadPackageIconResponse { request_id: RequestId::new(request_id), outcome: ReadPackageIconOutcome::Read { format, content } }
    })
}

/// Covers NUGET-052 and NUGET-063: the fields in their order, and a field that may be `null` is always there.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    for (value, expected) in examples() {
        // Act
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<ReadPackageIconResponse>(&json).expect("serialized output always deserializes"), value);
    }
}

/// Covers NUGET-052 and NUGET-063.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let (_, example) = examples().into_iter().next().expect("there is an example");
    let json = example.replacen('{', r#"{"extra":1,"#, 1);

    // Act
    let result = serde_json::from_str::<ReadPackageIconResponse>(&json);

    // Assert
    let error = result.expect_err("a message with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers NUGET-052 and NUGET-063.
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
            let results = [without, with_null].map(|fields| serde_json::from_value::<ReadPackageIconResponse>(Value::Object(fields)));

            // Assert
            assert!(removed.is_some(), "the example has no field {field}: {example}");
            assert!(results.iter().all(Result::is_err), "field: {field}, unexpected results: {results:?}");
        }
    }
}

proptest! {
    /// Covers NUGET-052 and NUGET-063.
    #[test]
    fn deserialize_when_given_a_serialized_value_should_return_the_same_value(value in any_value()) {
        // Arrange
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Act
        let round_tripped: ReadPackageIconResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, value);
    }
}
