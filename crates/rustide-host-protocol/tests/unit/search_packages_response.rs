//! Unit tests for [`SearchPackagesResponse`].

use proptest::{collection, option, prelude::*};
use serde_json::{Map, Value};

use crate::{FoundPackage, PackageFailure, PackageOwner, RequestId, SearchPackagesOutcome, SearchPackagesResponse};

/// The fields that must be there and hold a value.
const REQUIRED_FIELDS: &[&str] = &["requestId", "outcome"];

/// Returns values of every shape, each with its JSON.
fn examples() -> Vec<(SearchPackagesResponse, &'static str)> {
    vec![
        (
            SearchPackagesResponse {
                request_id: RequestId::new(3),
                outcome: SearchPackagesOutcome::Found {
                    packages: vec![FoundPackage {
                        name: "River.Water".to_owned(),
                        version: "2.0.0".to_owned(),
                        description: Some("Flows.".to_owned()),
                        authors: Some("Ann, Bo".to_owned()),
                        owners: vec![PackageOwner { name: "river".to_owned(), address: None }],
                        download_count: Some(187_000_000),
                        is_name_reserved: true,
                    }],
                    may_have_more: true,
                },
            },
            concat!(
                r#"{"requestId":3,"outcome":{"kind":"found","packages":[{"name":"River.Water","version":"2.0.0","description":"Flows.","authors":"Ann, Bo","#,
                r#""owners":[{"name":"river","address":null}],"downloadCount":187000000,"isNameReserved":true}],"mayHaveMore":true}}"#,
            ),
        ),
        (
            SearchPackagesResponse { request_id: RequestId::new(3), outcome: SearchPackagesOutcome::Cancelled },
            r#"{"requestId":3,"outcome":{"kind":"cancelled"}}"#,
        ),
        (
            SearchPackagesResponse { request_id: RequestId::new(3), outcome: SearchPackagesOutcome::Failed { failure: PackageFailure::UnknownSource } },
            r#"{"requestId":3,"outcome":{"kind":"failed","failure":{"kind":"unknownSource"}}}"#,
        ),
    ]
}

/// Returns a strategy for values with any texts and numbers.
fn any_value() -> impl Strategy<Value = SearchPackagesResponse> {
    let package = ("\\PC{0,32}", "\\PC{0,16}", option::of("\\PC{0,32}"), option::of("\\PC{0,32}"), option::of(0..=u64::MAX), any::<bool>()).prop_map(
        |(name, version, description, authors, download_count, is_name_reserved)| FoundPackage {
            owners: vec![PackageOwner { name: name.clone(), address: description.clone() }],
            name,
            version,
            description,
            authors,
            download_count,
            is_name_reserved,
        },
    );
    (0..=u64::MAX, collection::vec(package, 0..=3), any::<bool>()).prop_map(|(request_id, packages, may_have_more)| SearchPackagesResponse {
        request_id: RequestId::new(request_id),
        outcome: SearchPackagesOutcome::Found { packages, may_have_more },
    })
}

/// Covers NUGET-010, NUGET-011 and NUGET-063: the fields in their order, and a field that may be `null` is always there.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    for (value, expected) in examples() {
        // Act
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<SearchPackagesResponse>(&json).expect("serialized output always deserializes"), value);
    }
}

/// Covers NUGET-010, NUGET-011 and NUGET-063.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let (_, example) = examples().into_iter().next().expect("there is an example");
    let json = example.replacen('{', r#"{"extra":1,"#, 1);

    // Act
    let result = serde_json::from_str::<SearchPackagesResponse>(&json);

    // Assert
    let error = result.expect_err("a message with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers NUGET-010, NUGET-011 and NUGET-063.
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
            let results = [without, with_null].map(|fields| serde_json::from_value::<SearchPackagesResponse>(Value::Object(fields)));

            // Assert
            assert!(removed.is_some(), "the example has no field {field}: {example}");
            assert!(results.iter().all(Result::is_err), "field: {field}, unexpected results: {results:?}");
        }
    }
}

proptest! {
    /// Covers NUGET-010, NUGET-011 and NUGET-063.
    #[test]
    fn deserialize_when_given_a_serialized_value_should_return_the_same_value(value in any_value()) {
        // Arrange
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Act
        let round_tripped: SearchPackagesResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, value);
    }
}
