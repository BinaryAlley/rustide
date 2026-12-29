//! Unit tests for [`CheckPackagesResponse`].

use proptest::{collection, option, prelude::*};
use serde_json::{Map, Value};

use crate::{
    CheckPackagesOutcome, CheckPackagesResponse, CheckedPackage, PackageCheckResult, PackageDeprecation, PackageFailure, PackageIdentity, PackageVulnerability,
    RequestId, VulnerabilitySeverity,
};

/// The fields that must be there and hold a value.
const REQUIRED_FIELDS: &[&str] = &["requestId", "outcome"];

/// Returns values of every shape, each with its JSON.
fn examples() -> Vec<(CheckPackagesResponse, &'static str)> {
    vec![
        (
            CheckPackagesResponse {
                request_id: RequestId::new(3),
                outcome: CheckPackagesOutcome::Checked {
                    packages: vec![
                        CheckedPackage {
                            package: PackageIdentity { name: "River".to_owned(), version: "1.2.0".to_owned() },
                            result: PackageCheckResult::Known {
                                latest_stable_version: Some("2.0.0".to_owned()),
                                latest_version: Some("3.0.0-beta".to_owned()),
                                deprecation: Some(PackageDeprecation { reasons: Vec::new(), message: None, alternative: None }),
                                vulnerabilities: vec![PackageVulnerability { severity: VulnerabilitySeverity::High, address: None }],
                            },
                        },
                        CheckedPackage {
                            package: PackageIdentity { name: "Lake".to_owned(), version: "1.0.0".to_owned() },
                            result: PackageCheckResult::Unknown,
                        },
                        CheckedPackage {
                            package: PackageIdentity { name: "Own".to_owned(), version: "1.0.0".to_owned() },
                            result: PackageCheckResult::Failed { failure: PackageFailure::NotMapped },
                        },
                    ],
                },
            },
            concat!(
                r#"{"requestId":3,"outcome":{"kind":"checked","packages":["#,
                r#"{"package":{"name":"River","version":"1.2.0"},"result":{"kind":"known","latestStableVersion":"2.0.0","latestVersion":"3.0.0-beta","#,
                r#""deprecation":{"reasons":[],"message":null,"alternative":null},"vulnerabilities":[{"severity":"high","address":null}]}},"#,
                r#"{"package":{"name":"Lake","version":"1.0.0"},"result":{"kind":"unknown"}},"#,
                r#"{"package":{"name":"Own","version":"1.0.0"},"result":{"kind":"failed","failure":{"kind":"notMapped"}}}]}}"#,
            ),
        ),
        (
            CheckPackagesResponse { request_id: RequestId::new(3), outcome: CheckPackagesOutcome::Cancelled },
            r#"{"requestId":3,"outcome":{"kind":"cancelled"}}"#,
        ),
        (
            CheckPackagesResponse { request_id: RequestId::new(3), outcome: CheckPackagesOutcome::Failed { failure: PackageFailure::UnknownSource } },
            r#"{"requestId":3,"outcome":{"kind":"failed","failure":{"kind":"unknownSource"}}}"#,
        ),
    ]
}

/// Returns a strategy for values with any texts and numbers.
fn any_value() -> impl Strategy<Value = CheckPackagesResponse> {
    let result = prop_oneof![
        Just(PackageCheckResult::Unknown),
        (option::of("\\PC{0,16}"), option::of("\\PC{0,16}")).prop_map(|(latest_stable_version, latest_version)| PackageCheckResult::Known {
            latest_stable_version,
            latest_version,
            deprecation: None,
            vulnerabilities: Vec::new(),
        }),
    ];
    let package =
        ("\\PC{0,32}", "\\PC{0,16}", result).prop_map(|(name, version, result)| CheckedPackage { package: PackageIdentity { name, version }, result });
    (0..=u64::MAX, collection::vec(package, 0..=4)).prop_map(|(request_id, packages)| CheckPackagesResponse {
        request_id: RequestId::new(request_id),
        outcome: CheckPackagesOutcome::Checked { packages },
    })
}

/// Covers NUGET-051 and NUGET-063: the fields in their order, and a field that may be `null` is always there.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    for (value, expected) in examples() {
        // Act
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<CheckPackagesResponse>(&json).expect("serialized output always deserializes"), value);
    }
}

/// Covers NUGET-051 and NUGET-063.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let (_, example) = examples().into_iter().next().expect("there is an example");
    let json = example.replacen('{', r#"{"extra":1,"#, 1);

    // Act
    let result = serde_json::from_str::<CheckPackagesResponse>(&json);

    // Assert
    let error = result.expect_err("a message with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers NUGET-051 and NUGET-063.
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
            let results = [without, with_null].map(|fields| serde_json::from_value::<CheckPackagesResponse>(Value::Object(fields)));

            // Assert
            assert!(removed.is_some(), "the example has no field {field}: {example}");
            assert!(results.iter().all(Result::is_err), "field: {field}, unexpected results: {results:?}");
        }
    }
}

proptest! {
    /// Covers NUGET-051 and NUGET-063.
    #[test]
    fn deserialize_when_given_a_serialized_value_should_return_the_same_value(value in any_value()) {
        // Arrange
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Act
        let round_tripped: CheckPackagesResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, value);
    }
}
