//! Unit tests for [`TestResultsNotification`].

use proptest::{collection, option, prelude::*};

use crate::{RequestId, TestOutcome, TestResult, TestResultsNotification};

/// The JSON of a batch in which two tests began, one failed with everything the protocol can say about it, and one passed with nothing to say.
const EXAMPLE: &str = concat!(
    r#"{"requestId":3,"startedTestIdentifiers":["shop-tests|net10.0|3","shop-tests|net10.0|é𝄞"],"results":["#,
    r#"{"testIdentifier":"shop-tests|net10.0|1","outcome":"failed","durationMicroseconds":1500000,"message":"Expected 3\nbut found 4","#,
    r#""stackTrace":"   at Shop.Tests.CartTests.Adds_the_price() in C:\\Shop\\Shop.Tests\\CartTests.cs:line 14","standardOutput":"é𝄞\t","isTextCut":true},"#,
    r#"{"testIdentifier":"shop-tests|net10.0|2","outcome":"passed","durationMicroseconds":0,"message":null,"stackTrace":null,"standardOutput":null,"#,
    r#""isTextCut":false}]}"#,
);

/// Returns the batch [`EXAMPLE`] is the JSON of.
fn example() -> TestResultsNotification {
    TestResultsNotification {
        request_id: RequestId::new(3),
        started_test_identifiers: vec!["shop-tests|net10.0|3".to_owned(), "shop-tests|net10.0|é𝄞".to_owned()],
        results: vec![
            TestResult {
                test_identifier: "shop-tests|net10.0|1".to_owned(),
                outcome: TestOutcome::Failed,
                duration_microseconds: 1_500_000,
                message: Some("Expected 3\nbut found 4".to_owned()),
                stack_trace: Some("   at Shop.Tests.CartTests.Adds_the_price() in C:\\Shop\\Shop.Tests\\CartTests.cs:line 14".to_owned()),
                standard_output: Some("é𝄞\t".to_owned()),
                is_text_cut: true,
            },
            TestResult {
                test_identifier: "shop-tests|net10.0|2".to_owned(),
                outcome: TestOutcome::Passed,
                duration_microseconds: 0,
                message: None,
                stack_trace: None,
                standard_output: None,
                is_text_cut: false,
            },
        ],
    }
}

/// Covers TESTEXP-125: the fields of the notification and of each result in the order of the tables, and each `null` written.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Act
    let json = serde_json::to_string(&example()).expect("a notification always serializes");

    // Assert
    assert_eq!(json, EXAMPLE);
}

/// Covers TESTEXP-125.
#[test]
fn deserialize_when_given_the_wire_format_should_return_the_notification() {
    // Act
    let notification: TestResultsNotification = serde_json::from_str(EXAMPLE).expect("the example is the wire format");

    // Assert
    assert_eq!(notification, example());
}

/// Covers TESTEXP-125: a batch in which nothing began and nothing ended has two empty lists.
#[test]
fn serialize_when_nothing_happened_should_write_empty_lists() {
    // Arrange
    let notification = TestResultsNotification { request_id: RequestId::new(3), started_test_identifiers: Vec::new(), results: Vec::new() };

    // Act
    let json = serde_json::to_string(&notification).expect("a notification always serializes");

    // Assert
    assert_eq!(json, r#"{"requestId":3,"startedTestIdentifiers":[],"results":[]}"#);
    assert_eq!(serde_json::from_str::<TestResultsNotification>(&json).expect("serialized output always deserializes"), notification);
}

/// Covers TESTEXP-125: the four ways a test can end, as the wire names them.
#[test]
fn serialize_when_called_for_each_outcome_should_name_it() {
    // Arrange
    let cases = [
        (TestOutcome::Passed, r#""passed""#),
        (TestOutcome::Failed, r#""failed""#),
        (TestOutcome::Skipped, r#""skipped""#),
        (TestOutcome::ProcessEnded, r#""processEnded""#),
    ];

    for (outcome, expected) in cases {
        // Act
        let json = serde_json::to_string(&outcome).expect("an outcome always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<TestOutcome>(&json).expect("serialized output always deserializes"), outcome);
    }
}

/// Covers TESTEXP-125: a notification or a result with a field that is not listed, and an outcome that is not one of the four, are rejected.
#[test]
fn deserialize_when_json_has_an_unknown_field_or_outcome_should_fail() {
    // Arrange
    let cases = [
        ("on the notification", EXAMPLE.replace("{\"requestId\"", "{\"extra\":1,\"requestId\"")),
        ("on a result", EXAMPLE.replace("{\"testIdentifier\":\"shop-tests|net10.0|2\"", "{\"extra\":1,\"testIdentifier\":\"shop-tests|net10.0|2\"")),
        ("an unknown outcome", EXAMPLE.replace("\"passed\"", "\"extra\"")),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<TestResultsNotification>(&json);

        // Assert
        let error = result.expect_err("a batch the protocol does not define must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}

/// Covers TESTEXP-125: an outcome is one of the four texts exactly as written, and nothing else.
#[test]
fn deserialize_when_the_outcome_is_not_one_of_the_four_texts_should_fail() {
    // Arrange
    let cases = [
        ("another case of letters", r#""Passed""#),
        ("the name of the Rust variant", r#""ProcessEnded""#),
        ("words with a line between them", r#""process_ended""#),
        ("an outcome of a request", r#""cancelled""#),
        ("an empty text", r#""""#),
        ("a number", "0"),
        ("null", "null"),
        ("a list", r#"["passed"]"#),
    ];

    for (case, outcome) in cases {
        let json = EXAMPLE.replace(r#""outcome":"passed""#, &format!(r#""outcome":{outcome}"#));

        // Act
        let result = serde_json::from_str::<TestResultsNotification>(&json);

        // Assert
        assert_ne!(json, EXAMPLE, "case: {case}: the example does not hold what the case changes");
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

/// Covers TESTEXP-125.
#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Arrange
    let cases = [
        ("requestId", EXAMPLE.replace(r#""requestId":3,"#, "")),
        ("startedTestIdentifiers", EXAMPLE.replace(r#""startedTestIdentifiers":["shop-tests|net10.0|3","shop-tests|net10.0|é𝄞"],"#, "")),
        ("results", r#"{"requestId":3,"startedTestIdentifiers":[]}"#.to_owned()),
        ("testIdentifier", EXAMPLE.replace(r#""testIdentifier":"shop-tests|net10.0|2","#, "")),
        ("outcome", EXAMPLE.replace(r#""outcome":"passed","#, "")),
        ("durationMicroseconds", EXAMPLE.replace(r#""durationMicroseconds":0,"#, "")),
        ("isTextCut", EXAMPLE.replace(r#","isTextCut":false"#, "")),
    ];

    for (field, json) in cases {
        // Act
        let result = serde_json::from_str::<TestResultsNotification>(&json);

        // Assert
        assert_ne!(json, EXAMPLE, "case: {field}: the example does not hold what the case leaves out");
        let error = result.expect_err("a batch without a required field must be rejected");
        assert!(error.to_string().contains(field), "case: {field}, unexpected error: {error}");
    }
}

/// Covers TESTEXP-125: each field holds what the tables say and nothing else.
#[test]
fn deserialize_when_a_field_has_the_wrong_type_should_fail() {
    // Arrange
    let cases = [
        ("started tests that are null", r#""startedTestIdentifiers":["shop-tests|net10.0|3","shop-tests|net10.0|é𝄞"]"#, r#""startedTestIdentifiers":null"#),
        ("a started test that is a number", r#"["shop-tests|net10.0|3","#, "[3,"),
        ("a started test that is null", r#"["shop-tests|net10.0|3","#, "[null,"),
        ("no test identifier", r#""testIdentifier":"shop-tests|net10.0|2""#, r#""testIdentifier":null"#),
        ("a negative duration", r#""durationMicroseconds":1500000"#, r#""durationMicroseconds":-1"#),
        ("a duration that is text", r#""durationMicroseconds":1500000"#, r#""durationMicroseconds":"1500000""#),
        ("a duration with a fraction", r#""durationMicroseconds":1500000"#, r#""durationMicroseconds":1.5"#),
        ("no duration", r#""durationMicroseconds":0"#, r#""durationMicroseconds":null"#),
        ("a message that is a number", r#""message":null"#, r#""message":1"#),
        ("a stack trace that is a list of lines", r#""stackTrace":null"#, r#""stackTrace":["at A()"]"#),
        ("a standard output that is an object", r#""standardOutput":null"#, r#""standardOutput":{}"#),
        ("a cut mark that is null", r#""isTextCut":false"#, r#""isTextCut":null"#),
        ("a cut mark that is a number", r#""isTextCut":false"#, r#""isTextCut":0"#),
    ];

    for (case, from, to) in cases {
        let json = EXAMPLE.replace(from, to);

        // Act
        let result = serde_json::from_str::<TestResultsNotification>(&json);

        // Assert
        assert_ne!(json, EXAMPLE, "case: {case}: the example does not hold what the case changes");
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

/// Covers TESTEXP-125: a list is a list of what the table says, also when it is empty.
#[test]
fn deserialize_when_the_results_are_not_a_list_of_results_should_fail() {
    // Arrange
    let cases =
        [("null", "null"), ("an object", "{}"), ("a text", r#""none""#), ("a list of null", "[null]"), ("a list of tests", r#"["shop-tests|net10.0|2"]"#)];

    for (case, results) in cases {
        let json = format!(r#"{{"requestId":3,"startedTestIdentifiers":[],"results":{results}}}"#);

        // Act
        let result = serde_json::from_str::<TestResultsNotification>(&json);

        // Assert
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

/// Covers TESTEXP-125: a duration is counted in microseconds, so 32 bits would end after 71 minutes.
#[test]
fn deserialize_when_the_duration_does_not_fit_in_32_bits_should_keep_it() {
    // Arrange
    let json = EXAMPLE.replace(r#""durationMicroseconds":1500000"#, r#""durationMicroseconds":18446744073709551615"#);

    // Act
    let notification: TestResultsNotification = serde_json::from_str(&json).expect("the largest duration is a duration");

    // Assert
    assert_eq!(notification.results.first().map(|result| result.duration_microseconds), Some(u64::MAX));
}

/// Returns a strategy for one way a test can end.
fn outcome() -> impl Strategy<Value = TestOutcome> {
    prop_oneof![Just(TestOutcome::Passed), Just(TestOutcome::Failed), Just(TestOutcome::Skipped), Just(TestOutcome::ProcessEnded)]
}

/// Returns a strategy for one result.
fn test_result() -> impl Strategy<Value = TestResult> {
    ("\\PC{0,32}", outcome(), 0..=u64::MAX, option::of("\\PC{0,32}"), option::of("\\PC{0,32}"), option::of("\\PC{0,32}"), any::<bool>()).prop_map(
        |(test_identifier, outcome, duration_microseconds, message, stack_trace, standard_output, is_text_cut)| TestResult {
            test_identifier,
            outcome,
            duration_microseconds,
            message,
            stack_trace,
            standard_output,
            is_text_cut,
        },
    )
}

proptest! {
    /// Covers TESTEXP-125.
    #[test]
    fn deserialize_when_given_serialized_notification_should_return_the_same_notification(
        request_id in 0..=u64::MAX,
        started_test_identifiers in collection::vec("\\PC{0,32}", 0..=4),
        results in collection::vec(test_result(), 0..=4),
    ) {
        // Arrange
        let notification = TestResultsNotification { request_id: RequestId::new(request_id), started_test_identifiers, results };
        let json = serde_json::to_string(&notification).expect("a notification always serializes");

        // Act
        let round_tripped: TestResultsNotification = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, notification);
    }
}
