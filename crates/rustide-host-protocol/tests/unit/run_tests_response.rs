//! Unit tests for [`RunTestsResponse`].

use proptest::{collection, prelude::*};

use crate::{RequestId, RunTestsResponse, TestRequestOutcome};

/// The JSON of a response for a run in which two chosen tests were not there any more and one project had not been built.
const EXAMPLE: &str = concat!(
    r#"{"requestId":3,"outcome":"completed","missingTestCount":2,"notBuiltProjectPaths":["C:/Shop/Café.Tests/Café.Tests.csproj"],"#,
    r#""durationMilliseconds":12400}"#,
);

/// Returns the response [`EXAMPLE`] is the JSON of.
fn example() -> RunTestsResponse {
    RunTestsResponse {
        request_id: RequestId::new(3),
        outcome: TestRequestOutcome::Completed,
        missing_test_count: 2,
        not_built_project_paths: vec!["C:/Shop/Café.Tests/Café.Tests.csproj".to_owned()],
        duration_milliseconds: 12_400,
    }
}

/// Covers TESTEXP-128: the fields in the order the requirement names them.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Act
    let json = serde_json::to_string(&example()).expect("a response always serializes");

    // Assert
    assert_eq!(json, EXAMPLE);
    assert_eq!(serde_json::from_str::<RunTestsResponse>(&json).expect("serialized output always deserializes"), example());
}

/// Covers TESTEXP-128: the outcome has the values of TESTEXP-127, as the wire names them.
#[test]
fn serialize_when_called_should_produce_the_wire_format_of_each_outcome() {
    // Arrange
    let cases = [(TestRequestOutcome::Completed, "completed"), (TestRequestOutcome::Cancelled, "cancelled"), (TestRequestOutcome::Failed, "failed")];

    for (outcome, expected) in cases {
        let response = RunTestsResponse { outcome, missing_test_count: 0, not_built_project_paths: Vec::new(), ..example() };

        // Act
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Assert
        assert_eq!(json, format!(r#"{{"requestId":3,"outcome":"{expected}","missingTestCount":0,"notBuiltProjectPaths":[],"durationMilliseconds":12400}}"#));
        assert_eq!(serde_json::from_str::<RunTestsResponse>(&json).expect("serialized output always deserializes"), response);
    }
}

/// Covers TESTEXP-128: a response with a field that is not listed, such as one of `discoverTestsResponse`, and an outcome that is not one of the three,
/// are rejected.
#[test]
fn deserialize_when_json_has_an_unknown_field_or_outcome_should_fail() {
    // Arrange
    let cases = [
        ("an unknown field", EXAMPLE.replace("{\"requestId\"", "{\"extra\":1,\"requestId\""), "extra"),
        ("a field of the other response", EXAMPLE.replace("\"missingTestCount\":2", "\"missingTestCount\":2,\"testProjectCount\":1"), "testProjectCount"),
        ("an unknown outcome", EXAMPLE.replace("\"completed\"", "\"extra\""), "extra"),
        ("an outcome of a build", EXAMPLE.replace("\"completed\"", "\"succeeded\""), "succeeded"),
        ("an outcome of a test", EXAMPLE.replace("\"completed\"", "\"processEnded\""), "processEnded"),
        ("another case of letters", EXAMPLE.replace("\"completed\"", "\"Completed\""), "Completed"),
    ];

    for (case, json, named) in cases {
        // Act
        let result = serde_json::from_str::<RunTestsResponse>(&json);

        // Assert
        let error = result.expect_err("a response the protocol does not define must be rejected");
        assert!(error.to_string().contains(named), "case: {case}, unexpected error: {error}");
    }
}

/// Covers TESTEXP-128.
#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Arrange
    let cases = [
        ("requestId", EXAMPLE.replace(r#""requestId":3,"#, "")),
        ("outcome", EXAMPLE.replace(r#""outcome":"completed","#, "")),
        ("missingTestCount", EXAMPLE.replace(r#""missingTestCount":2,"#, "")),
        ("notBuiltProjectPaths", EXAMPLE.replace(r#""notBuiltProjectPaths":["C:/Shop/Café.Tests/Café.Tests.csproj"],"#, "")),
        ("durationMilliseconds", EXAMPLE.replace(r#","durationMilliseconds":12400"#, "")),
    ];

    for (field, json) in cases {
        // Act
        let result = serde_json::from_str::<RunTestsResponse>(&json);

        // Assert
        assert_ne!(json, EXAMPLE, "case: {field}: the example does not hold what the case leaves out");
        let error = result.expect_err("a response without a required field must be rejected");
        assert!(error.to_string().contains(field), "case: {field}, unexpected error: {error}");
    }
}

/// Covers TESTEXP-128: each field holds a value of its kind and nothing else.
#[test]
fn deserialize_when_a_field_has_the_wrong_type_should_fail() {
    // Arrange
    let cases = [
        ("an outcome that is a number", r#""outcome":"completed""#, r#""outcome":0"#),
        ("no outcome", r#""outcome":"completed""#, r#""outcome":null"#),
        ("a negative count", r#""missingTestCount":2"#, r#""missingTestCount":-2"#),
        ("a count that is text", r#""missingTestCount":2"#, r#""missingTestCount":"2""#),
        ("a count past 32 bits", r#""missingTestCount":2"#, r#""missingTestCount":4294967296"#),
        ("a count that is the missing tests", r#""missingTestCount":2"#, r#""missingTestCount":["shop-tests|net10.0|1"]"#),
        ("paths that are null", r#""notBuiltProjectPaths":["C:/Shop/Café.Tests/Café.Tests.csproj"]"#, r#""notBuiltProjectPaths":null"#),
        ("a path that is null", r#"["C:/Shop/Café.Tests/Café.Tests.csproj"]"#, "[null]"),
        ("a negative duration", r#""durationMilliseconds":12400"#, r#""durationMilliseconds":-1"#),
        ("a duration that is text", r#""durationMilliseconds":12400"#, r#""durationMilliseconds":"12400""#),
        ("no duration", r#""durationMilliseconds":12400"#, r#""durationMilliseconds":null"#),
    ];

    for (case, from, to) in cases {
        let json = EXAMPLE.replace(from, to);

        // Act
        let result = serde_json::from_str::<RunTestsResponse>(&json);

        // Assert
        assert_ne!(json, EXAMPLE, "case: {case}: the example does not hold what the case changes");
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

/// Returns a strategy for one way a request can end.
fn outcome() -> impl Strategy<Value = TestRequestOutcome> {
    prop_oneof![Just(TestRequestOutcome::Completed), Just(TestRequestOutcome::Cancelled), Just(TestRequestOutcome::Failed)]
}

proptest! {
    /// Covers TESTEXP-128.
    #[test]
    fn deserialize_when_given_serialized_response_should_return_the_same_response(
        request_id in 0..=u64::MAX,
        outcome in outcome(),
        missing_test_count in 0..=u32::MAX,
        not_built_project_paths in collection::vec("\\PC{0,32}", 0..=4),
        duration_milliseconds in 0..=u64::MAX,
    ) {
        // Arrange
        let response =
            RunTestsResponse { request_id: RequestId::new(request_id), outcome, missing_test_count, not_built_project_paths, duration_milliseconds };
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Act
        let round_tripped: RunTestsResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, response);
    }
}
