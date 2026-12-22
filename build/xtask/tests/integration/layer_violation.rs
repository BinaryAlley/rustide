//! Integration tests for [`LayerViolation`] and [`find_layer_violations`].

use xtask::{Layer, LayerViolation, WorkspaceMetadata, find_layer_violations};

#[test]
fn find_layer_violations_when_crates_depend_on_lower_or_same_layers_should_return_none() {
    // Arrange
    let metadata = WorkspaceMetadata::from_json(
        br#"{"packages":[
            {"name":"rustide-text","id":"text","dependencies":[{"name":"rustide-text","kind":"dev","optional":false}],"features":{}},
            {"name":"rustide-syntax","id":"syntax","dependencies":[{"name":"rustide-text","kind":null,"optional":false}],"features":{}},
            {"name":"rustide-platform","id":"platform","dependencies":[{"name":"rustide-syntax","kind":null,"optional":false}],"features":{}}
        ],"workspace_members":["text","syntax","platform"]}"#,
    )
    .expect("the metadata is valid");

    // Act
    let violations = find_layer_violations(&metadata);

    // Assert
    assert_eq!(violations, []);
}

#[test]
fn find_layer_violations_when_crate_depends_on_a_higher_layer_should_report_it() {
    // Arrange
    let cases = [("", "null"), ("dev ", r#""dev""#), ("build ", r#""build""#)];

    for (case, kind) in cases {
        let json = format!(
            r#"{{"packages":[
                {{"name":"rustide-text","id":"text","dependencies":[{{"name":"rustide-editor","kind":{kind},"optional":false}}],"features":{{}}}},
                {{"name":"rustide-editor","id":"editor","dependencies":[],"features":{{}}}}
            ],"workspace_members":["text","editor"]}}"#
        );
        let metadata = WorkspaceMetadata::from_json(json.as_bytes()).expect("the metadata is valid");

        // Act
        let violations = find_layer_violations(&metadata);

        // Assert
        let expected = LayerViolation::HigherLayerDependency {
            crate_name: "rustide-text".to_owned(),
            crate_layer: Layer::Zero,
            dependency_name: "rustide-editor".to_owned(),
            dependency_layer: Layer::Two,
        };
        assert_eq!(violations, [expected], "case: {case}dependency");
    }
}

#[test]
fn find_layer_violations_when_crate_is_not_in_the_table_should_report_it_once() {
    // Arrange
    let metadata = WorkspaceMetadata::from_json(
        br#"{"packages":[
            {"name":"rustide-unknown","id":"unknown","dependencies":[],"features":{}},
            {"name":"rustide-text","id":"text","dependencies":[{"name":"rustide-unknown","kind":null,"optional":false}],"features":{}}
        ],"workspace_members":["unknown","text"]}"#,
    )
    .expect("the metadata is valid");

    // Act
    let violations = find_layer_violations(&metadata);

    // Assert
    assert_eq!(violations, [LayerViolation::UnlistedCrate { crate_name: "rustide-unknown".to_owned() }]);
}

#[test]
fn find_layer_violations_when_test_support_is_a_dev_dependency_or_behind_fixtures_should_return_none() {
    // Arrange
    let metadata = WorkspaceMetadata::from_json(
        br#"{"packages":[
            {"name":"rustide-testkit","id":"testkit","dependencies":[],"features":{}},
            {"name":"rustide-text","id":"text","dependencies":[{"name":"rustide-testkit","kind":null,"optional":true},{"name":"rustide-testkit","kind":"dev","optional":false}],"features":{"fixtures":["dep:rustide-testkit"]}}
        ],"workspace_members":["testkit","text"]}"#,
    )
    .expect("the metadata is valid");

    // Act
    let violations = find_layer_violations(&metadata);

    // Assert
    assert_eq!(violations, []);
}

#[test]
fn find_layer_violations_when_test_support_is_used_outside_fixtures_should_report_it() {
    // Arrange
    let cases = [
        ("a normal dependency", r#"{"name":"rustide-testkit","kind":null,"optional":false}"#, r#"{"fixtures":["dep:rustide-testkit"]}"#),
        ("an optional dependency behind another feature", r#"{"name":"rustide-testkit","kind":null,"optional":true}"#, r#"{"other":["dep:rustide-testkit"]}"#),
        ("a build dependency", r#"{"name":"rustide-testkit","kind":"build","optional":false}"#, "{}"),
    ];

    for (case, dependency, features) in cases {
        let json = format!(
            r#"{{"packages":[
                {{"name":"rustide-testkit","id":"testkit","dependencies":[],"features":{{}}}},
                {{"name":"rustide-text","id":"text","dependencies":[{dependency}],"features":{features}}}
            ],"workspace_members":["testkit","text"]}}"#
        );
        let metadata = WorkspaceMetadata::from_json(json.as_bytes()).expect("the metadata is valid");

        // Act
        let violations = find_layer_violations(&metadata);

        // Assert
        let expected = LayerViolation::TestSupportOutsideFixtures { crate_name: "rustide-text".to_owned(), dependency_name: "rustide-testkit".to_owned() };
        assert_eq!(violations, [expected], "case: {case}");
    }
}

#[test]
fn find_layer_violations_when_crate_depends_on_build_tooling_should_report_it() {
    // Arrange
    let metadata = WorkspaceMetadata::from_json(
        br#"{"packages":[
            {"name":"xtask","id":"xtask","dependencies":[],"features":{}},
            {"name":"rustide-cli","id":"cli","dependencies":[{"name":"xtask","kind":"dev","optional":false}],"features":{}}
        ],"workspace_members":["xtask","cli"]}"#,
    )
    .expect("the metadata is valid");

    // Act
    let violations = find_layer_violations(&metadata);

    // Assert
    assert_eq!(violations, [LayerViolation::DependencyOnBuildTooling { crate_name: "rustide-cli".to_owned(), dependency_name: "xtask".to_owned() }]);
}

#[test]
fn find_layer_violations_when_feature_crate_depends_on_a_feature_crate_should_report_it() {
    // Arrange
    let metadata = WorkspaceMetadata::from_json(
        br#"{"packages":[
            {"name":"rustide-user-interface","id":"interface","dependencies":[],"features":{}},
            {"name":"rustide-solution-explorer","id":"explorer","dependencies":[
                {"name":"rustide-user-interface","kind":null,"optional":false},
                {"name":"rustide-solution-explorer","kind":null,"optional":false}
            ],"features":{}}
        ],"workspace_members":["interface","explorer"]}"#,
    )
    .expect("the metadata is valid");

    // Act
    let violations = find_layer_violations(&metadata);

    // Assert
    assert_eq!(
        violations,
        [LayerViolation::FeatureDependency { crate_name: "rustide-solution-explorer".to_owned(), dependency_name: "rustide-solution-explorer".to_owned() }]
    );
}

/// Covers AGENTS.md rule 21 with the fixtures of a crate (docs/technical/templates/RustTestConventions.md): a feature crate's integration tests use its own
/// fixtures through a dev-dependency on itself, which is no dependency on another feature crate.
#[test]
fn find_layer_violations_when_a_feature_crate_uses_its_own_fixtures_in_its_tests_should_return_none() {
    // Arrange
    let metadata = WorkspaceMetadata::from_json(
        br#"{"packages":[
            {"name":"rustide-user-interface","id":"interface","dependencies":[],"features":{}},
            {"name":"rustide-solution-explorer","id":"explorer","dependencies":[
                {"name":"rustide-user-interface","kind":null,"optional":false},
                {"name":"rustide-solution-explorer","kind":"dev","optional":false}
            ],"features":{"fixtures":[]}}
        ],"workspace_members":["interface","explorer"]}"#,
    )
    .expect("the metadata is valid");

    // Act
    let violations = find_layer_violations(&metadata);

    // Assert
    assert_eq!(violations, []);
}

#[test]
fn find_layer_violations_when_dependency_is_outside_the_workspace_should_ignore_it() {
    // Arrange
    let metadata = WorkspaceMetadata::from_json(
        br#"{"packages":[
            {"name":"rustide-text","id":"text","dependencies":[{"name":"rustide-editor","kind":null,"optional":false},{"name":"xtask","kind":null,"optional":false}],"features":{}}
        ],"workspace_members":["text"]}"#,
    )
    .expect("the metadata is valid");

    // Act
    let violations = find_layer_violations(&metadata);

    // Assert
    assert_eq!(violations, []);
}

#[test]
fn find_layer_violations_when_support_crates_depend_on_layered_crates_should_return_none() {
    // Arrange
    let metadata = WorkspaceMetadata::from_json(
        br#"{"packages":[
            {"name":"rustide-cli","id":"cli","dependencies":[],"features":{}},
            {"name":"rustide-testkit","id":"testkit","dependencies":[{"name":"rustide-cli","kind":null,"optional":false}],"features":{}},
            {"name":"xtask","id":"xtask","dependencies":[{"name":"rustide-cli","kind":null,"optional":false}],"features":{}}
        ],"workspace_members":["cli","testkit","xtask"]}"#,
    )
    .expect("the metadata is valid");

    // Act
    let violations = find_layer_violations(&metadata);

    // Assert
    assert_eq!(violations, []);
}

#[test]
fn to_string_when_called_should_name_the_crates_and_layers() {
    // Arrange
    let cases = [
        (LayerViolation::UnlistedCrate { crate_name: "rustide-unknown".to_owned() }, vec!["rustide-unknown"]),
        (
            LayerViolation::HigherLayerDependency {
                crate_name: "rustide-text".to_owned(),
                crate_layer: Layer::Zero,
                dependency_name: "rustide-editor".to_owned(),
                dependency_layer: Layer::Two,
            },
            vec!["rustide-text", "L0", "rustide-editor", "L2"],
        ),
        (
            LayerViolation::TestSupportOutsideFixtures { crate_name: "rustide-text".to_owned(), dependency_name: "rustide-testkit".to_owned() },
            vec!["rustide-text", "rustide-testkit", "fixtures"],
        ),
        (LayerViolation::DependencyOnBuildTooling { crate_name: "rustide-cli".to_owned(), dependency_name: "xtask".to_owned() }, vec!["rustide-cli", "xtask"]),
        (
            LayerViolation::FeatureDependency { crate_name: "rustide-solution-explorer".to_owned(), dependency_name: "rustide-other-feature".to_owned() },
            vec!["rustide-solution-explorer", "rustide-other-feature"],
        ),
    ];

    for (violation, expected_parts) in cases {
        // Act
        let message = violation.to_string();

        // Assert
        assert!(expected_parts.iter().all(|part| message.contains(part)), "case: {violation:?}, message: {message}");
    }
}
