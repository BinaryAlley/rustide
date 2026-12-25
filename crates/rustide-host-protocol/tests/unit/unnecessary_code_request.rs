//! Unit tests for [`UnnecessaryCodeRequest`].

use proptest::prelude::*;

use crate::{RequestId, UnnecessaryCodeRequest};

/// Covers SYNTAX-092.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let request = UnnecessaryCodeRequest { request_id: RequestId::new(9), path: "C:/Sample/Shelf.cs".to_owned(), version: 4 };

    // Act
    let json = serde_json::to_string(&request).expect("a request always serializes");

    // Assert
    assert_eq!(json, r#"{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4}"#);
}

/// Covers SYNTAX-092.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<UnnecessaryCodeRequest>(r#"{"requestId":9,"path":"C:/a.cs","version":4,"extra":1}"#);

    // Assert
    let error = result.expect_err("a request with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers SYNTAX-092.
#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Arrange
    let cases =
        [("requestId", r#"{"path":"C:/a.cs","version":4}"#), ("path", r#"{"requestId":9,"version":4}"#), ("version", r#"{"requestId":9,"path":"C:/a.cs"}"#)];

    for (field, json) in cases {
        // Act
        let result = serde_json::from_str::<UnnecessaryCodeRequest>(json);

        // Assert
        let error = result.expect_err("a request without a field must be rejected");
        assert!(error.to_string().contains(field), "case: {field}, unexpected error: {error}");
    }
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(
        request_id in 0..=u64::MAX,
        path in "\\PC{0,32}",
        version in 0..=u64::MAX,
    ) {
        // Arrange
        let request = UnnecessaryCodeRequest { request_id: RequestId::new(request_id), path, version };
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: UnnecessaryCodeRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
