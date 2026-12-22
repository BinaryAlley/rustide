//! Unit tests for [`TestRunStartedNotification`].

use proptest::prelude::*;

use crate::{RequestId, TestRunStartedNotification};

/// Covers TESTEXP-124: the request and the number of tests that will run, also when that number is 0.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let cases = [("some tests", 1_204, r#"{"requestId":3,"testCount":1204}"#), ("no test", 0, r#"{"requestId":3,"testCount":0}"#)];

    for (case, test_count, expected) in cases {
        let notification = TestRunStartedNotification { request_id: RequestId::new(3), test_count };

        // Act
        let json = serde_json::to_string(&notification).expect("a notification always serializes");

        // Assert
        assert_eq!(json, expected, "case: {case}");
        assert_eq!(serde_json::from_str::<TestRunStartedNotification>(&json).expect("serialized output always deserializes"), notification, "case: {case}");
    }
}

/// Covers TESTEXP-124: a notification with a field that is not listed, or without one that is, is rejected.
#[test]
fn deserialize_when_json_does_not_fit_should_name_the_problem() {
    // Arrange
    let cases = [
        ("an unknown field", r#"{"requestId":3,"testCount":1,"extra":1}"#, "extra"),
        ("no count", r#"{"requestId":3}"#, "testCount"),
        ("no request", r#"{"testCount":1}"#, "requestId"),
    ];

    for (case, json, named) in cases {
        // Act
        let result = serde_json::from_str::<TestRunStartedNotification>(json);

        // Assert
        let error = result.expect_err("a notification that does not fit must be rejected");
        assert!(error.to_string().contains(named), "case: {case}, unexpected error: {error}");
    }
}

/// Covers TESTEXP-124: the count is a whole number of 0 or more.
#[test]
fn deserialize_when_the_count_is_no_count_should_fail() {
    // Arrange
    let cases = [("negative", "-1"), ("a text", r#""1""#), ("null", "null"), ("with a fraction", "1.5"), ("past 32 bits", "4294967296"), ("a list", "[1]")];

    for (case, test_count) in cases {
        let json = format!(r#"{{"requestId":3,"testCount":{test_count}}}"#);

        // Act
        let result = serde_json::from_str::<TestRunStartedNotification>(&json);

        // Assert
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

proptest! {
    /// Covers TESTEXP-124.
    #[test]
    fn deserialize_when_given_serialized_notification_should_return_the_same_notification(request_id in 0..=u64::MAX, test_count in 0..=u32::MAX) {
        // Arrange
        let notification = TestRunStartedNotification { request_id: RequestId::new(request_id), test_count };
        let json = serde_json::to_string(&notification).expect("a notification always serializes");

        // Act
        let round_tripped: TestRunStartedNotification = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, notification);
    }
}
