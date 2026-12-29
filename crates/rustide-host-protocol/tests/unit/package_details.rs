//! Unit tests for [`PackageDetails`].

use proptest::{collection, option, prelude::*};
use serde_json::{Map, Value};

use crate::{
    PackageDependency, PackageDependencyGroup, PackageDetails, PackageIdentity, PackageLicense, PackageOwner, PackageVulnerability, VulnerabilitySeverity,
};

/// The fields that must be there and hold a value.
const REQUIRED_FIELDS: &[&str] = &["package", "owners", "isNameReserved", "mustAcceptLicense", "vulnerabilities", "dependencyGroups", "leftOutDependencyCount"];

/// Returns values of every shape, each with its JSON.
fn examples() -> Vec<(PackageDetails, &'static str)> {
    vec![(
        PackageDetails {
            package: PackageIdentity { name: "River".to_owned(), version: "1.2.0".to_owned() },
            description: Some("Flows.".to_owned()),
            authors: Some("Ann".to_owned()),
            owners: vec![PackageOwner { name: "river".to_owned(), address: None }],
            is_name_reserved: true,
            license: Some(PackageLicense::File { address: None }),
            must_accept_license: true,
            download_count: Some(12),
            published_date: Some("2026-12-29".to_owned()),
            project_address: Some("https://a.example/river".to_owned()),
            source_page_address: Some("https://a.example/packages/river".to_owned()),
            report_address: Some("https://a.example/report".to_owned()),
            deprecation: None,
            vulnerabilities: vec![PackageVulnerability { severity: VulnerabilitySeverity::Low, address: None }],
            dependency_groups: vec![PackageDependencyGroup {
                framework: Some("net8.0".to_owned()),
                dependencies: vec![PackageDependency { name: "Water".to_owned(), version_range: Some("[6.0.0, )".to_owned()) }],
            }],
            left_out_dependency_count: 1,
        },
        concat!(
            r#"{"package":{"name":"River","version":"1.2.0"},"description":"Flows.","authors":"Ann","owners":[{"name":"river","address":null}],"#,
            r#""isNameReserved":true,"license":{"kind":"file","address":null},"mustAcceptLicense":true,"downloadCount":12,"publishedDate":"2026-12-29","#,
            r#""projectAddress":"https://a.example/river","sourcePageAddress":"https://a.example/packages/river","reportAddress":"https://a.example/report","#,
            r#""deprecation":null,"vulnerabilities":[{"severity":"low","address":null}],"dependencyGroups":[{"framework":"net8.0","#,
            r#""dependencies":[{"name":"Water","versionRange":"[6.0.0, )"}]}],"leftOutDependencyCount":1}"#,
        ),
    )]
}

/// Returns a strategy for values with any texts and numbers.
fn any_value() -> impl Strategy<Value = PackageDetails> {
    let dependency = ("\\PC{0,32}", option::of("\\PC{0,16}")).prop_map(|(name, version_range)| PackageDependency { name, version_range });
    let group =
        (option::of("\\PC{0,16}"), collection::vec(dependency, 0..=2)).prop_map(|(framework, dependencies)| PackageDependencyGroup { framework, dependencies });
    ("\\PC{0,32}", "\\PC{0,16}", option::of("\\PC{0,32}"), option::of(0..=u64::MAX), any::<bool>(), collection::vec(group, 0..=2), 0..=u32::MAX).prop_map(
        |(name, version, text, download_count, is_name_reserved, dependency_groups, left_out_dependency_count)| PackageDetails {
            package: PackageIdentity { name, version },
            description: text.clone(),
            authors: text.clone(),
            owners: Vec::new(),
            is_name_reserved,
            license: text.clone().map(|address| PackageLicense::Address { address }),
            must_accept_license: !is_name_reserved,
            download_count,
            published_date: text.clone(),
            project_address: text.clone(),
            source_page_address: text.clone(),
            report_address: text,
            deprecation: None,
            vulnerabilities: Vec::new(),
            dependency_groups,
            left_out_dependency_count,
        },
    )
}

/// Covers NUGET-020 and NUGET-026: the fields in their order, and a field that may be `null` is always there.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    for (value, expected) in examples() {
        // Act
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<PackageDetails>(&json).expect("serialized output always deserializes"), value);
    }
}

/// Covers NUGET-020 and NUGET-026.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let (_, example) = examples().into_iter().next().expect("there is an example");
    let json = example.replacen('{', r#"{"extra":1,"#, 1);

    // Act
    let result = serde_json::from_str::<PackageDetails>(&json);

    // Assert
    let error = result.expect_err("a message with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers NUGET-020 and NUGET-026.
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
            let results = [without, with_null].map(|fields| serde_json::from_value::<PackageDetails>(Value::Object(fields)));

            // Assert
            assert!(removed.is_some(), "the example has no field {field}: {example}");
            assert!(results.iter().all(Result::is_err), "field: {field}, unexpected results: {results:?}");
        }
    }
}

proptest! {
    /// Covers NUGET-020 and NUGET-026.
    #[test]
    fn deserialize_when_given_a_serialized_value_should_return_the_same_value(value in any_value()) {
        // Arrange
        let json = serde_json::to_string(&value).expect("a message always serializes");

        // Act
        let round_tripped: PackageDetails = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, value);
    }
}
