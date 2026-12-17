//! Unit tests for [`PackageDependency`].

use crate::PackageDependency;

#[test]
fn is_development_when_kind_is_given_should_be_true_only_for_dev_dependencies() {
    // Arrange
    let cases = [
        (r#"{"name":"serde","kind":null,"optional":false}"#, false),
        (r#"{"name":"serde","kind":"dev","optional":false}"#, true),
        (r#"{"name":"serde","kind":"build","optional":false}"#, false),
    ];

    for (json, expected) in cases {
        let dependency: PackageDependency = serde_json::from_str(json).expect("the case is a valid dependency");

        // Act
        let is_development = dependency.is_development();

        // Assert
        assert_eq!(is_development, expected, "case: {json}");
    }
}

#[test]
fn is_optional_when_optional_is_given_should_return_it() {
    // Arrange
    let cases = [(r#"{"name":"serde","kind":null,"optional":true}"#, true), (r#"{"name":"serde","kind":null,"optional":false}"#, false)];

    for (json, expected) in cases {
        let dependency: PackageDependency = serde_json::from_str(json).expect("the case is a valid dependency");

        // Act
        let is_optional = dependency.is_optional();

        // Assert
        assert_eq!(is_optional, expected, "case: {json}");
    }
}

#[test]
fn name_when_called_should_return_the_package_name() {
    // Arrange
    let dependency: PackageDependency =
        serde_json::from_str(r#"{"name":"serde_json","rename":"json","kind":null,"optional":false}"#).expect("the dependency is valid");

    // Act
    let name = dependency.name();

    // Assert
    assert_eq!(name, "serde_json");
}

#[test]
fn deserialize_when_kind_is_unknown_should_fail() {
    // Act
    let result = serde_json::from_str::<PackageDependency>(r#"{"name":"serde","kind":"other","optional":false}"#);

    // Assert
    let error = result.expect_err("an unknown dependency kind must be rejected");
    assert!(error.to_string().contains("other"), "unexpected error: {error}");
}
