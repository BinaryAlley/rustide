//! Unit tests for [`TestOutputNotification`].

use proptest::{collection, prelude::*};

use crate::{RequestId, TestOutput, TestOutputNotification, TestOutputSeverity};

/// The JSON of a batch with a line of each severity, of which the last holds a line break, a tab and a control character.
const EXAMPLE: &str = concat!(
    r#"{"requestId":3,"outputs":[{"severity":"information","text":"Looking for tests in Shop.Tests"},"#,
    r#"{"severity":"warning","text":"é𝄞"},{"severity":"error","text":"The run stopped:\r\n\tno test host\u0007"}]}"#,
);

/// Returns the batch [`EXAMPLE`] is the JSON of.
fn example() -> TestOutputNotification {
    TestOutputNotification {
        request_id: RequestId::new(3),
        outputs: vec![
            TestOutput { severity: TestOutputSeverity::Information, text: "Looking for tests in Shop.Tests".to_owned() },
            TestOutput { severity: TestOutputSeverity::Warning, text: "é𝄞".to_owned() },
            TestOutput { severity: TestOutputSeverity::Error, text: "The run stopped:\r\n\tno test host\u{7}".to_owned() },
        ],
    }
}

/// Covers TESTEXP-126: the request and the outputs in order, each with its severity before its text.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Act
    let json = serde_json::to_string(&example()).expect("a notification always serializes");

    // Assert
    assert_eq!(json, EXAMPLE);
}

/// Covers TESTEXP-126: texts are passed through unchanged, with their line breaks and control characters.
#[test]
fn deserialize_when_given_the_wire_format_should_return_the_notification() {
    // Act
    let notification: TestOutputNotification = serde_json::from_str(EXAMPLE).expect("the example is the wire format");

    // Assert
    assert_eq!(notification, example());
}

/// Covers TESTEXP-126: the three severities, as the wire names them.
#[test]
fn serialize_when_called_for_each_severity_should_name_it() {
    // Arrange
    let cases =
        [(TestOutputSeverity::Information, r#""information""#), (TestOutputSeverity::Warning, r#""warning""#), (TestOutputSeverity::Error, r#""error""#)];

    for (severity, expected) in cases {
        // Act
        let json = serde_json::to_string(&severity).expect("a severity always serializes");

        // Assert
        assert_eq!(json, expected);
        assert_eq!(serde_json::from_str::<TestOutputSeverity>(&json).expect("serialized output always deserializes"), severity);
    }
}

/// Covers TESTEXP-126: a notification or an output with a field that is not listed, and a severity that is not one of the three, are rejected.
#[test]
fn deserialize_when_json_has_an_unknown_field_or_severity_should_fail() {
    // Arrange
    let cases = [
        ("on the notification", EXAMPLE.replace("{\"requestId\"", "{\"extra\":1,\"requestId\"")),
        ("on an output", EXAMPLE.replace("{\"severity\":\"warning\"", "{\"extra\":1,\"severity\":\"warning\"")),
        ("an unknown severity", EXAMPLE.replace("\"warning\"", "\"extra\"")),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<TestOutputNotification>(&json);

        // Assert
        let error = result.expect_err("a batch the protocol does not define must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}

/// Covers TESTEXP-126: a severity is one of the three texts exactly as written, and nothing else. `message` is a severity of a build, not of tests.
#[test]
fn deserialize_when_the_severity_is_not_one_of_the_three_texts_should_fail() {
    // Arrange
    let cases = [
        ("another case of letters", r#""Warning""#),
        ("a severity of a build", r#""message""#),
        ("a shortened word", r#""info""#),
        ("an empty text", r#""""#),
        ("a number", "1"),
        ("null", "null"),
    ];

    for (case, severity) in cases {
        let json = EXAMPLE.replace(r#""severity":"warning""#, &format!(r#""severity":{severity}"#));

        // Act
        let result = serde_json::from_str::<TestOutputNotification>(&json);

        // Assert
        assert_ne!(json, EXAMPLE, "case: {case}: the example does not hold what the case changes");
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

/// Covers TESTEXP-126.
#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Arrange
    let cases = [
        ("requestId", EXAMPLE.replace(r#""requestId":3,"#, "")),
        ("outputs", r#"{"requestId":3}"#.to_owned()),
        ("severity", EXAMPLE.replace(r#""severity":"warning","#, "")),
        ("text", EXAMPLE.replace(r#","text":"é𝄞""#, "")),
    ];

    for (field, json) in cases {
        // Act
        let result = serde_json::from_str::<TestOutputNotification>(&json);

        // Assert
        assert_ne!(json, EXAMPLE, "case: {field}: the example does not hold what the case leaves out");
        let error = result.expect_err("a batch without a required field must be rejected");
        assert!(error.to_string().contains(field), "case: {field}, unexpected error: {error}");
    }
}

/// Covers TESTEXP-126: the outputs are a list of objects, and each text is a text.
#[test]
fn deserialize_when_the_outputs_are_not_a_list_of_outputs_should_fail() {
    // Arrange
    let cases = [
        ("null", "null"),
        ("an object", r#"{"severity":"error","text":"a"}"#),
        ("a text", r#""a""#),
        ("a list of null", "[null]"),
        ("a list of texts", r#"["a"]"#),
        ("an output whose text is null", r#"[{"severity":"error","text":null}]"#),
        ("an output whose text is a number", r#"[{"severity":"error","text":1}]"#),
        ("an output whose text is a list of lines", r#"[{"severity":"error","text":["a","b"]}]"#),
    ];

    for (case, outputs) in cases {
        let json = format!(r#"{{"requestId":3,"outputs":{outputs}}}"#);

        // Act
        let result = serde_json::from_str::<TestOutputNotification>(&json);

        // Assert
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

/// Returns a strategy for one output, whose text can hold any character, control characters among them.
fn output() -> impl Strategy<Value = TestOutput> {
    (
        prop_oneof![Just(TestOutputSeverity::Information), Just(TestOutputSeverity::Warning), Just(TestOutputSeverity::Error)],
        collection::vec(any::<char>(), 0..=32),
    )
        .prop_map(|(severity, characters)| TestOutput { severity, text: characters.into_iter().collect() })
}

proptest! {
    /// Covers TESTEXP-126.
    #[test]
    fn deserialize_when_given_serialized_notification_should_return_the_same_notification(
        request_id in 0..=u64::MAX,
        outputs in collection::vec(output(), 0..=4),
    ) {
        // Arrange
        let notification = TestOutputNotification { request_id: RequestId::new(request_id), outputs };
        let json = serde_json::to_string(&notification).expect("a notification always serializes");

        // Act
        let round_tripped: TestOutputNotification = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, notification);
    }
}
