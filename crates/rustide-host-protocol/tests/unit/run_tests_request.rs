//! Unit tests for [`RunTestsRequest`].

use proptest::{collection, option, prelude::*};

use crate::{RequestId, RunTestsRequest, TestProjectSelection};

/// The JSON of a request that runs two chosen tests of `Shop.Tests` for one target framework, and all tests of `Café.Tests` for each one it has.
const EXAMPLE: &str = concat!(
    r#"{"requestId":3,"solutionPath":"C:/Shop/Shop.slnx","configuration":"Release","platform":"Any CPU","projects":["#,
    r#"{"projectPath":"C:/Shop/Shop.Tests/Shop.Tests.csproj","targetFramework":"net10.0","testIdentifiers":["shop-tests|net10.0|1","shop-tests|net10.0|é𝄞"]},"#,
    r#"{"projectPath":"C:/Shop/Café.Tests/Café.Tests.csproj","targetFramework":null,"testIdentifiers":null}]}"#,
);

/// Returns the request [`EXAMPLE`] is the JSON of.
fn example() -> RunTestsRequest {
    RunTestsRequest {
        request_id: RequestId::new(3),
        solution_path: "C:/Shop/Shop.slnx".to_owned(),
        configuration: Some("Release".to_owned()),
        platform: Some("Any CPU".to_owned()),
        projects: Some(vec![
            TestProjectSelection {
                project_path: "C:/Shop/Shop.Tests/Shop.Tests.csproj".to_owned(),
                target_framework: Some("net10.0".to_owned()),
                test_identifiers: Some(vec!["shop-tests|net10.0|1".to_owned(), "shop-tests|net10.0|é𝄞".to_owned()]),
            },
            TestProjectSelection { project_path: "C:/Shop/Café.Tests/Café.Tests.csproj".to_owned(), target_framework: None, test_identifiers: None },
        ]),
    }
}

/// Covers TESTEXP-122: the fields of the request and of each object of `projects` in the order of the tables.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Act
    let json = serde_json::to_string(&example()).expect("a request always serializes");

    // Assert
    assert_eq!(json, EXAMPLE);
}

/// Covers TESTEXP-122.
#[test]
fn deserialize_when_given_the_wire_format_should_return_the_request() {
    // Act
    let request: RunTestsRequest = serde_json::from_str(EXAMPLE).expect("the example is the wire format");

    // Assert
    assert_eq!(request, example());
}

/// Covers TESTEXP-122: a field that may be `null` is always there, also when everything is to run.
#[test]
fn serialize_when_everything_is_to_run_should_write_each_null() {
    // Arrange
    let cases = [
        (
            "all tests of every test project",
            RunTestsRequest { configuration: None, platform: None, projects: None, ..example() },
            r#"{"requestId":3,"solutionPath":"C:/Shop/Shop.slnx","configuration":null,"platform":null,"projects":null}"#,
        ),
        (
            "no project at all",
            RunTestsRequest { configuration: None, platform: None, projects: Some(Vec::new()), ..example() },
            r#"{"requestId":3,"solutionPath":"C:/Shop/Shop.slnx","configuration":null,"platform":null,"projects":[]}"#,
        ),
        (
            "no test of a project",
            RunTestsRequest {
                configuration: None,
                platform: None,
                projects: Some(vec![TestProjectSelection { project_path: "a.csproj".to_owned(), target_framework: None, test_identifiers: Some(Vec::new()) }]),
                ..example()
            },
            concat!(
                r#"{"requestId":3,"solutionPath":"C:/Shop/Shop.slnx","configuration":null,"platform":null,"#,
                r#""projects":[{"projectPath":"a.csproj","targetFramework":null,"testIdentifiers":[]}]}"#,
            ),
        ),
    ];

    for (case, request, expected) in cases {
        // Act
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Assert
        assert_eq!(json, expected, "case: {case}");
        assert_eq!(serde_json::from_str::<RunTestsRequest>(&json).expect("serialized output always deserializes"), request, "case: {case}");
    }
}

/// Covers TESTEXP-122: a request or an object of `projects` with a field that is not listed is rejected.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let cases = [
        ("on the request", EXAMPLE.replace("{\"requestId\"", "{\"extra\":1,\"requestId\"")),
        ("on a project", EXAMPLE.replace("{\"projectPath\":\"C:/Shop/Shop.Tests", "{\"extra\":1,\"projectPath\":\"C:/Shop/Shop.Tests")),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<RunTestsRequest>(&json);

        // Assert
        let error = result.expect_err("a request with an unknown field must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}

/// Covers TESTEXP-122.
#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Arrange
    let cases = [
        ("requestId", EXAMPLE.replace(r#""requestId":3,"#, "")),
        ("solutionPath", EXAMPLE.replace(r#""solutionPath":"C:/Shop/Shop.slnx","#, "")),
        ("projectPath", EXAMPLE.replace(r#""projectPath":"C:/Shop/Café.Tests/Café.Tests.csproj","#, "")),
    ];

    for (field, json) in cases {
        // Act
        let result = serde_json::from_str::<RunTestsRequest>(&json);

        // Assert
        assert_ne!(json, EXAMPLE, "case: {field}: the example does not hold what the case leaves out");
        let error = result.expect_err("a request without a required field must be rejected");
        assert!(error.to_string().contains(field), "case: {field}, unexpected error: {error}");
    }
}

/// Covers TESTEXP-122: each field holds what the tables say and nothing else.
#[test]
fn deserialize_when_a_field_has_the_wrong_type_should_fail() {
    // Arrange
    let cases = [
        ("a request id that is text", r#""requestId":3"#, r#""requestId":"3""#),
        ("no solution path", r#""solutionPath":"C:/Shop/Shop.slnx""#, r#""solutionPath":null"#),
        ("projects that are one object", r#""projects":[{"#, r#""projects":{"#),
        (
            "a project that is its path",
            r#"{"projectPath":"C:/Shop/Café.Tests/Café.Tests.csproj","targetFramework":null,"testIdentifiers":null}"#,
            r#""a.csproj""#,
        ),
        ("a project that is null", r#"{"projectPath":"C:/Shop/Café.Tests/Café.Tests.csproj","targetFramework":null,"testIdentifiers":null}"#, "null"),
        ("no project path", r#""projectPath":"C:/Shop/Café.Tests/Café.Tests.csproj""#, r#""projectPath":null"#),
        ("a target framework that is a number", r#""targetFramework":"net10.0""#, r#""targetFramework":10"#),
        ("test identifiers that are one text", r#""testIdentifiers":["shop-tests|net10.0|1","#, r#""testIdentifiers":"shop-tests|net10.0|1",""#),
        ("a test identifier that is a number", r#"["shop-tests|net10.0|1","#, "[1,"),
        ("a test identifier that is null", r#"["shop-tests|net10.0|1","#, "[null,"),
    ];

    for (case, from, to) in cases {
        let json = EXAMPLE.replace(from, to);

        // Act
        let result = serde_json::from_str::<RunTestsRequest>(&json);

        // Assert
        assert_ne!(json, EXAMPLE, "case: {case}: the example does not hold what the case changes");
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

/// Returns a strategy for one object of `projects`.
fn selection() -> impl Strategy<Value = TestProjectSelection> {
    ("\\PC{0,32}", option::of("\\PC{0,16}"), option::of(collection::vec("\\PC{0,32}", 0..=4)))
        .prop_map(|(project_path, target_framework, test_identifiers)| TestProjectSelection { project_path, target_framework, test_identifiers })
}

proptest! {
    /// Covers TESTEXP-122.
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(
        request_id in 0..=u64::MAX,
        solution_path in "\\PC{0,32}",
        configuration in option::of("\\PC{0,16}"),
        platform in option::of("\\PC{0,16}"),
        projects in option::of(collection::vec(selection(), 0..=3)),
    ) {
        // Arrange
        let request = RunTestsRequest { request_id: RequestId::new(request_id), solution_path, configuration, platform, projects };
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: RunTestsRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
