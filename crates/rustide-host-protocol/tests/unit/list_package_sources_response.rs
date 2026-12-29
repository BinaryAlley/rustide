//! Unit tests for [`ListPackageSourcesResponse`].

use proptest::{collection, prelude::*};
use serde_json::{Map, Value};

use crate::{ListPackageSourcesOutcome, ListPackageSourcesResponse, PackageFailure, PackageSource, PackageSourcePlace, RequestId};

/// The fields that must be there and hold a value.
const REQUIRED_FIELDS: &[&str] = &["requestId", "outcome"];

/// Returns values of every shape, each with its JSON.
fn examples() -> Vec<(ListPackageSourcesResponse, &'static str)> {
    vec![
        (
            ListPackageSourcesResponse {
                request_id: RequestId::new(3),
                outcome: ListPackageSourcesOutcome::Listed {
                    sources: vec![
                        PackageSource {
                            name: "nuget.org".to_owned(),
                            place: PackageSourcePlace::Server { address: "https://api.nuget.org".to_owned() },
                            is_enabled: true,
                        },
                        PackageSource { name: "Own".to_owned(), place: PackageSourcePlace::Folder { path: "D:/Packages".to_owned() }, is_enabled: false },
                    ],
                },
            },
            concat!(
                r#"{"requestId":3,"outcome":{"kind":"listed","sources":["#,
                r#"{"name":"nuget.org","place":{"kind":"server","address":"https://api.nuget.org"},"isEnabled":true},"#,
                r#"{"name":"Own","place":{"kind":"folder","path":"D:/Packages"},"isEnabled":false}]}}"#,
            ),
        ),
        (
            ListPackageSourcesResponse { request_id: RequestId::new(3), outcome: ListPackageSourcesOutcome::Cancelled },
            r#"{"requestId":3,"outcome":{"kind":"cancelled"}}"#,
        ),
        (
            ListPackageSourcesResponse {
                request_id: RequestId::new(3),
                outcome: ListPackageSourcesOutcome::Failed { failure: PackageFailure::Failed { message: "bad file".to_owned() } },
            },
            r#"{"requestId":3,"outcome":{"kind":"failed","failure":{"kind":"failed","message":"bad file"}}}"#,
        ),
    ]
}

/// Returns a strategy for values with any texts and numbers.
fn any_value() -> impl Strategy<Value = ListPackageSourcesResponse> {
    let source = ("\\PC{0,32}", "\\PC{0,32}", any::<bool>()).prop_map(|(name, path, is_enabled)| PackageSource {
        name,
        place: PackageSourcePlace::Folder { path },
        is_enabled,
    });
    (0..=u64::MAX, collection::vec(source, 0..=4)).prop_map(|(request_id, sources)| ListPackageSourcesResponse {
        request_id: RequestId::new(request_id),
        outcome: ListPackageSourcesOutcome::Listed { sources },
    })
}

/// Covers NUGET-061 and NUGET-063: the fields in their order, and a field that may be `null` is always there.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    for (value, expected) in examples() {
        // Act
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<ListPackageSourcesResponse>(&json).expect("serialized output always deserializes"), value);
    }
}

/// Covers NUGET-061 and NUGET-063.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let (_, example) = examples().into_iter().next().expect("there is an example");
    let json = example.replacen('{', r#"{"extra":1,"#, 1);

    // Act
    let result = serde_json::from_str::<ListPackageSourcesResponse>(&json);

    // Assert
    let error = result.expect_err("a message with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers NUGET-061 and NUGET-063.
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
            let results = [without, with_null].map(|fields| serde_json::from_value::<ListPackageSourcesResponse>(Value::Object(fields)));

            // Assert
            assert!(removed.is_some(), "the example has no field {field}: {example}");
            assert!(results.iter().all(Result::is_err), "field: {field}, unexpected results: {results:?}");
        }
    }
}

proptest! {
    /// Covers NUGET-061 and NUGET-063.
    #[test]
    fn deserialize_when_given_a_serialized_value_should_return_the_same_value(value in any_value()) {
        // Arrange
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Act
        let round_tripped: ListPackageSourcesResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, value);
    }
}
