//! Unit tests for [`WorkspacePackage`].

use crate::{PackageDependency, WorkspacePackage};

#[test]
fn feature_enables_dependency_when_feature_lists_the_dependency_should_return_true() {
    // Arrange
    let cases = [r#"{"fixtures":["dep:rustide-testkit"]}"#, r#"{"fixtures":["rustide-testkit"]}"#, r#"{"fixtures":["dep:proptest","dep:rustide-testkit"]}"#];

    for features in cases {
        let package: WorkspacePackage = serde_json::from_str(&format!(r#"{{"name":"rustide-text","id":"text","dependencies":[],"features":{features}}}"#))
            .expect("the case is a valid package");

        // Act
        let enables = package.feature_enables_dependency("fixtures", "rustide-testkit");

        // Assert
        assert!(enables, "case: {features}");
    }
}

#[test]
fn feature_enables_dependency_when_feature_does_not_list_the_dependency_should_return_false() {
    // Arrange
    let cases = [
        "{}",
        r#"{"fixtures":[]}"#,
        r#"{"other":["dep:rustide-testkit"]}"#,
        r#"{"fixtures":["dep:rustide-testkit-extra"]}"#,
        r#"{"fixtures":["rustide-testkit/feature"]}"#,
    ];

    for features in cases {
        let package: WorkspacePackage = serde_json::from_str(&format!(r#"{{"name":"rustide-text","id":"text","dependencies":[],"features":{features}}}"#))
            .expect("the case is a valid package");

        // Act
        let enables = package.feature_enables_dependency("fixtures", "rustide-testkit");

        // Assert
        assert!(!enables, "case: {features}");
    }
}

#[test]
fn dependencies_when_manifest_declares_some_should_return_them_in_order() {
    // Arrange
    let package: WorkspacePackage = serde_json::from_str(
        r#"{"name":"rustide-text","id":"text","dependencies":[{"name":"thiserror","kind":null,"optional":false},{"name":"proptest","kind":"dev","optional":false}],"features":{}}"#,
    )
    .expect("the package is valid");

    // Act
    let dependencies = package.dependencies();

    // Assert
    let names: Vec<&str> = dependencies.iter().map(PackageDependency::name).collect();
    assert_eq!(names, ["thiserror", "proptest"]);
}

#[test]
fn name_when_called_should_return_the_package_name() {
    // Arrange
    let package: WorkspacePackage =
        serde_json::from_str(r#"{"name":"rustide-text","id":"text-id","dependencies":[],"features":{}}"#).expect("the package is valid");

    // Act
    let name = package.name();

    // Assert
    assert_eq!(name, "rustide-text");
}

#[test]
fn id_when_called_should_return_the_package_id() {
    // Arrange
    let package: WorkspacePackage =
        serde_json::from_str(r#"{"name":"rustide-text","id":"text-id","dependencies":[],"features":{}}"#).expect("the package is valid");

    // Act
    let id = package.id();

    // Assert
    assert_eq!(id, "text-id");
}
