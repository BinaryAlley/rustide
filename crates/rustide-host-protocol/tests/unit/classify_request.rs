//! Unit tests for [`ClassifyRequest`].

use proptest::prelude::*;

use crate::{ClassifyRequest, RequestId, Utf16Offset};

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let request = ClassifyRequest {
        request_id: RequestId::new(9),
        path: "C:/Sample/Shelf.cs".to_owned(),
        version: 4,
        start: Utf16Offset::new(10),
        end: Utf16Offset::new(52),
        colorize_regular_expressions: true,
        colorize_json: false,
    };

    // Act
    let json = serde_json::to_string(&request).expect("a request always serializes");

    // Assert
    assert_eq!(json, r#"{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"start":10,"end":52,"colorizeRegularExpressions":true,"colorizeJson":false}"#);
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<ClassifyRequest>(
        r#"{"requestId":9,"path":"C:/a.cs","version":4,"start":0,"end":1,"colorizeRegularExpressions":true,"colorizeJson":true,"extra":1}"#,
    );

    // Assert
    let error = result.expect_err("a request with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers SYNTAX-092: no flag has a default.
#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Arrange
    let cases = [
        ("version", r#"{"requestId":9,"path":"C:/a.cs","start":0,"end":1,"colorizeRegularExpressions":true,"colorizeJson":true}"#),
        ("colorizeRegularExpressions", r#"{"requestId":9,"path":"C:/a.cs","version":4,"start":0,"end":1,"colorizeJson":true}"#),
        ("colorizeJson", r#"{"requestId":9,"path":"C:/a.cs","version":4,"start":0,"end":1,"colorizeRegularExpressions":true}"#),
    ];

    for (field, json) in cases {
        // Act
        let result = serde_json::from_str::<ClassifyRequest>(json);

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
        start in 0..=u32::MAX,
        end in 0..=u32::MAX,
        colorize_regular_expressions: bool,
        colorize_json: bool,
    ) {
        // Arrange
        let request = ClassifyRequest { request_id: RequestId::new(request_id), path, version, start: Utf16Offset::new(start), end: Utf16Offset::new(end), colorize_regular_expressions, colorize_json };
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: ClassifyRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
