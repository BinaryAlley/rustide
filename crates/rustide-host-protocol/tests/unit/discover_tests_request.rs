//! Unit tests for [`DiscoverTestsRequest`].

use proptest::{collection, option, prelude::*};

use crate::{DiscoverTestsRequest, RequestId};

/// Returns a request for the solution `Shop` whose optional fields are `configuration`, `platform` and `project_paths`.
fn request(configuration: Option<&str>, platform: Option<&str>, project_paths: Option<&[&str]>) -> DiscoverTestsRequest {
    DiscoverTestsRequest {
        request_id: RequestId::new(3),
        solution_path: "C:/Shop/Shop.slnx".to_owned(),
        configuration: configuration.map(str::to_owned),
        platform: platform.map(str::to_owned),
        project_paths: project_paths.map(|paths| paths.iter().map(|&path| path.to_owned()).collect()),
    }
}

/// Covers TESTEXP-121: the fields in the order of the table, and a field that may be `null` is always there.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let cases = [
        (
            "the solution's default and every test project",
            request(None, None, None),
            r#"{"requestId":3,"solutionPath":"C:/Shop/Shop.slnx","configuration":null,"platform":null,"projectPaths":null}"#,
        ),
        (
            "a chosen pair and chosen projects",
            request(Some("Release"), Some("Any CPU"), Some(&["C:/Shop/Shop.Tests/Shop.Tests.csproj", "C:/Shop/Café.Tests/Café.Tests.csproj"])),
            concat!(
                r#"{"requestId":3,"solutionPath":"C:/Shop/Shop.slnx","configuration":"Release","platform":"Any CPU","#,
                r#""projectPaths":["C:/Shop/Shop.Tests/Shop.Tests.csproj","C:/Shop/Café.Tests/Café.Tests.csproj"]}"#,
            ),
        ),
        (
            "no project at all",
            request(None, None, Some(&[])),
            r#"{"requestId":3,"solutionPath":"C:/Shop/Shop.slnx","configuration":null,"platform":null,"projectPaths":[]}"#,
        ),
    ];

    for (case, request, expected) in cases {
        // Act
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Assert
        assert_eq!(json, expected, "case: {case}");
        assert_eq!(serde_json::from_str::<DiscoverTestsRequest>(&json).expect("serialized output always deserializes"), request, "case: {case}");
    }
}

/// Covers TESTEXP-121: a request with a field that is not listed is rejected.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<DiscoverTestsRequest>(
        r#"{"requestId":3,"solutionPath":"C:/Shop/Shop.slnx","configuration":null,"platform":null,"projectPaths":null,"extra":1}"#,
    );

    // Assert
    let error = result.expect_err("a request with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers TESTEXP-121.
#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Arrange
    let cases = [
        ("requestId", r#"{"solutionPath":"C:/Shop/Shop.slnx","configuration":null,"platform":null,"projectPaths":null}"#),
        ("solutionPath", r#"{"requestId":3,"configuration":null,"platform":null,"projectPaths":null}"#),
    ];

    for (field, json) in cases {
        // Act
        let result = serde_json::from_str::<DiscoverTestsRequest>(json);

        // Assert
        let error = result.expect_err("a request without a required field must be rejected");
        assert!(error.to_string().contains(field), "case: {field}, unexpected error: {error}");
    }
}

/// Covers TESTEXP-121: each field holds what the table says and nothing else.
#[test]
fn deserialize_when_a_field_has_the_wrong_type_should_fail() {
    // Arrange
    let valid_json = serde_json::to_string(&request(Some("Debug"), Some("x64"), Some(&["a.csproj"]))).expect("a request always serializes");
    let cases = [
        ("a request id that is text", r#""requestId":3"#, r#""requestId":"3""#),
        ("a negative request id", r#""requestId":3"#, r#""requestId":-3"#),
        ("no solution path", r#""solutionPath":"C:/Shop/Shop.slnx""#, r#""solutionPath":null"#),
        ("a configuration that is a number", r#""configuration":"Debug""#, r#""configuration":1"#),
        ("a platform that is a list", r#""platform":"x64""#, r#""platform":["x64"]"#),
        ("project paths that are one text", r#""projectPaths":["a.csproj"]"#, r#""projectPaths":"a.csproj""#),
        ("a project path that is a number", r#""projectPaths":["a.csproj"]"#, r#""projectPaths":[1]"#),
        ("a project path that is null", r#""projectPaths":["a.csproj"]"#, r#""projectPaths":[null]"#),
    ];

    for (case, from, to) in cases {
        let json = valid_json.replace(from, to);

        // Act
        let result = serde_json::from_str::<DiscoverTestsRequest>(&json);

        // Assert
        assert_ne!(json, valid_json, "case: {case}: the example does not hold what the case changes");
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

proptest! {
    /// Covers TESTEXP-121.
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(
        request_id in 0..=u64::MAX,
        solution_path in "\\PC{0,32}",
        configuration in option::of("\\PC{0,16}"),
        platform in option::of("\\PC{0,16}"),
        project_paths in option::of(collection::vec("\\PC{0,32}", 0..=4)),
    ) {
        // Arrange
        let request = DiscoverTestsRequest { request_id: RequestId::new(request_id), solution_path, configuration, platform, project_paths };
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: DiscoverTestsRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
