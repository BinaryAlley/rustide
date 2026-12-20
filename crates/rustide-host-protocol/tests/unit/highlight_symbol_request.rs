//! Unit tests for [`HighlightSymbolRequest`].

use proptest::prelude::*;

use crate::{HighlightSymbolRequest, RequestId, Utf16Offset};

/// Covers SYMHIGH-030.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let request = HighlightSymbolRequest { request_id: RequestId::new(9), path: "C:/Sample/Shelf.cs".to_owned(), version: 4, position: Utf16Offset::new(13) };

    // Act
    let json = serde_json::to_string(&request).expect("a request always serializes");

    // Assert
    assert_eq!(json, r#"{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"position":13}"#);
}

/// Covers SYMHIGH-030.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<HighlightSymbolRequest>(r#"{"requestId":9,"path":"C:/a.cs","version":4,"position":0,"extra":1}"#);

    // Assert
    let error = result.expect_err("a request with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers SYMHIGH-030.
#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Arrange
    let cases = [
        ("requestId", r#"{"path":"C:/a.cs","version":4,"position":0}"#),
        ("path", r#"{"requestId":9,"version":4,"position":0}"#),
        ("version", r#"{"requestId":9,"path":"C:/a.cs","position":0}"#),
        ("position", r#"{"requestId":9,"path":"C:/a.cs","version":4}"#),
    ];

    for (field, json) in cases {
        // Act
        let result = serde_json::from_str::<HighlightSymbolRequest>(json);

        // Assert
        let error = result.expect_err("a request without a required field must be rejected");
        assert!(error.to_string().contains(field), "case: {field}, unexpected error: {error}");
    }
}

proptest! {
    /// Covers SYMHIGH-030.
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(
        request_id in 0..=u64::MAX,
        path in "\\PC{0,32}",
        version in 0..=u64::MAX,
        position in 0..=u32::MAX,
    ) {
        // Arrange
        let request = HighlightSymbolRequest { request_id: RequestId::new(request_id), path, version, position: Utf16Offset::new(position) };
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: HighlightSymbolRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
