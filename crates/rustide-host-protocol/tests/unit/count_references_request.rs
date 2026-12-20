//! Unit tests for [`CountReferencesRequest`].

use proptest::prelude::*;

use crate::{CountReferencesRequest, RequestId, Utf16Offset};

/// Covers REFHINT-030.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let request =
        CountReferencesRequest { request_id: RequestId::new(9), path: "C:/Sample/Shelf.cs".to_owned(), version: 4, position: Utf16Offset::new(13), limit: 99 };

    // Act
    let json = serde_json::to_string(&request).expect("a request always serializes");

    // Assert
    assert_eq!(json, r#"{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"position":13,"limit":99}"#);
}

/// Covers REFHINT-030.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<CountReferencesRequest>(r#"{"requestId":9,"path":"C:/a.cs","version":4,"position":0,"limit":1,"extra":1}"#);

    // Assert
    let error = result.expect_err("a request with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers REFHINT-030.
#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Arrange
    let cases = [
        ("requestId", r#"{"path":"C:/a.cs","version":4,"position":0,"limit":1}"#),
        ("path", r#"{"requestId":9,"version":4,"position":0,"limit":1}"#),
        ("version", r#"{"requestId":9,"path":"C:/a.cs","position":0,"limit":1}"#),
        ("position", r#"{"requestId":9,"path":"C:/a.cs","version":4,"limit":1}"#),
        ("limit", r#"{"requestId":9,"path":"C:/a.cs","version":4,"position":0}"#),
    ];

    for (field, json) in cases {
        // Act
        let result = serde_json::from_str::<CountReferencesRequest>(json);

        // Assert
        let error = result.expect_err("a request without a required field must be rejected");
        assert!(error.to_string().contains(field), "case: {field}, unexpected error: {error}");
    }
}

proptest! {
    /// Covers REFHINT-030.
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(
        request_id in 0..=u64::MAX,
        path in "\\PC{0,32}",
        version in 0..=u64::MAX,
        position in 0..=u32::MAX,
        limit in 0..=u32::MAX,
    ) {
        // Arrange
        let request = CountReferencesRequest { request_id: RequestId::new(request_id), path, version, position: Utf16Offset::new(position), limit };
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: CountReferencesRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
