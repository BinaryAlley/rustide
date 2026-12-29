//! Unit tests for [`ListInstalledPackagesResponse`].

use proptest::{collection, option, prelude::*};
use serde_json::{Map, Value};

use crate::{InstalledPackage, InstalledPackageLevel, ListInstalledPackagesOutcome, ListInstalledPackagesResponse, PackageFailure, PackageObstacle, RequestId};

/// The fields that must be there and hold a value.
const REQUIRED_FIELDS: &[&str] = &["requestId", "outcome"];

/// Returns values of every shape, each with its JSON.
fn examples() -> Vec<(ListInstalledPackagesResponse, &'static str)> {
    vec![
        (
            ListInstalledPackagesResponse {
                request_id: RequestId::new(3),
                outcome: ListInstalledPackagesOutcome::Listed {
                    frameworks: vec!["net11.0".to_owned()],
                    packages: vec![
                        InstalledPackage {
                            name: "River".to_owned(),
                            version: Some("1.2.0".to_owned()),
                            level: InstalledPackageLevel::TopLevel {
                                version_range: Some("[1.0.0, 2.0.0)".to_owned()),
                                obstacle: Some(PackageObstacle::VersionRange),
                            },
                            frameworks: vec!["net11.0".to_owned()],
                            description: Some("Flows.".to_owned()),
                            authors: Some("Ann".to_owned()),
                        },
                        InstalledPackage {
                            name: "Water".to_owned(),
                            version: None,
                            level: InstalledPackageLevel::Transitive,
                            frameworks: vec!["net11.0".to_owned()],
                            description: None,
                            authors: None,
                        },
                    ],
                    left_out_count: 2,
                },
            },
            concat!(
                r#"{"requestId":3,"outcome":{"kind":"listed","frameworks":["net11.0"],"packages":["#,
                r#"{"name":"River","version":"1.2.0","level":{"kind":"topLevel","versionRange":"[1.0.0, 2.0.0)","obstacle":"versionRange"},"#,
                r#""frameworks":["net11.0"],"description":"Flows.","authors":"Ann"},"#,
                r#"{"name":"Water","version":null,"level":{"kind":"transitive"},"frameworks":["net11.0"],"description":null,"authors":null}],"leftOutCount":2}}"#,
            ),
        ),
        (
            ListInstalledPackagesResponse { request_id: RequestId::new(3), outcome: ListInstalledPackagesOutcome::NotRestored },
            r#"{"requestId":3,"outcome":{"kind":"notRestored"}}"#,
        ),
        (
            ListInstalledPackagesResponse { request_id: RequestId::new(3), outcome: ListInstalledPackagesOutcome::Cancelled },
            r#"{"requestId":3,"outcome":{"kind":"cancelled"}}"#,
        ),
        (
            ListInstalledPackagesResponse {
                request_id: RequestId::new(3),
                outcome: ListInstalledPackagesOutcome::Failed { failure: PackageFailure::NoSdk { requested_version: None, global_json_path: None } },
            },
            r#"{"requestId":3,"outcome":{"kind":"failed","failure":{"kind":"noSdk","requestedVersion":null,"globalJsonPath":null}}}"#,
        ),
    ]
}

/// Returns a strategy for values with any texts and numbers.
fn any_value() -> impl Strategy<Value = ListInstalledPackagesResponse> {
    let level = prop_oneof![
        Just(InstalledPackageLevel::Transitive),
        option::of("\\PC{0,16}").prop_map(|version_range| InstalledPackageLevel::TopLevel { version_range, obstacle: Some(PackageObstacle::CentralVersions) }),
    ];
    let package = ("\\PC{0,32}", option::of("\\PC{0,16}"), level, collection::vec("\\PC{0,16}", 0..=2), option::of("\\PC{0,32}")).prop_map(
        |(name, version, level, frameworks, description)| InstalledPackage { authors: description.clone(), name, version, level, frameworks, description },
    );
    (0..=u64::MAX, collection::vec("\\PC{0,16}", 0..=2), collection::vec(package, 0..=3), 0..=u32::MAX).prop_map(
        |(request_id, frameworks, packages, left_out_count)| ListInstalledPackagesResponse {
            request_id: RequestId::new(request_id),
            outcome: ListInstalledPackagesOutcome::Listed { frameworks, packages, left_out_count },
        },
    )
}

/// Covers NUGET-012, NUGET-050 and NUGET-057: the fields in their order, and a field that may be `null` is always there.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    for (value, expected) in examples() {
        // Act
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<ListInstalledPackagesResponse>(&json).expect("serialized output always deserializes"), value);
    }
}

/// Covers NUGET-012, NUGET-050 and NUGET-057.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let (_, example) = examples().into_iter().next().expect("there is an example");
    let json = example.replacen('{', r#"{"extra":1,"#, 1);

    // Act
    let result = serde_json::from_str::<ListInstalledPackagesResponse>(&json);

    // Assert
    let error = result.expect_err("a message with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers NUGET-012, NUGET-050 and NUGET-057.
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
            let results = [without, with_null].map(|fields| serde_json::from_value::<ListInstalledPackagesResponse>(Value::Object(fields)));

            // Assert
            assert!(removed.is_some(), "the example has no field {field}: {example}");
            assert!(results.iter().all(Result::is_err), "field: {field}, unexpected results: {results:?}");
        }
    }
}

proptest! {
    /// Covers NUGET-012, NUGET-050 and NUGET-057.
    #[test]
    fn deserialize_when_given_a_serialized_value_should_return_the_same_value(value in any_value()) {
        // Arrange
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Act
        let round_tripped: ListInstalledPackagesResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, value);
    }
}
