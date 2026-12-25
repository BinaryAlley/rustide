//! Unit tests for [`FindReferencesRequest`].

use proptest::prelude::*;

use crate::{FindReferencesRequest, RequestId, Utf16Offset};

/// Covers FINDREF-024.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let request = FindReferencesRequest { request_id: RequestId::new(9), path: "C:/Sample/Shelf.cs".to_owned(), version: 4, position: Utf16Offset::new(13) };

    // Act
    let json = serde_json::to_string(&request).expect("a request always serializes");

    // Assert
    assert_eq!(json, r#"{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"position":13}"#);
}

/// Covers FINDREF-024.
#[test]
fn deserialize_when_json_does_not_fit_the_protocol_should_fail() {
    // Arrange
    let cases = [
        ("unknown field", "extra", r#"{"requestId":9,"path":"C:/a.cs","version":4,"position":0,"extra":1}"#),
        ("no request", "requestId", r#"{"path":"C:/a.cs","version":4,"position":0}"#),
        ("no path", "path", r#"{"requestId":9,"version":4,"position":0}"#),
        ("no version", "version", r#"{"requestId":9,"path":"C:/a.cs","position":0}"#),
        ("no position", "position", r#"{"requestId":9,"path":"C:/a.cs","version":4}"#),
        ("negative position", "-1", r#"{"requestId":9,"path":"C:/a.cs","version":4,"position":-1}"#),
    ];

    for (case, named, json) in cases {
        // Act
        let result = serde_json::from_str::<FindReferencesRequest>(json);

        // Assert
        let error = result.expect_err("a request that does not fit the protocol must be rejected");
        assert!(error.to_string().contains(named), "case: {case}, unexpected error: {error}");
    }
}

proptest! {
    /// Covers FINDREF-024.
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(
        request_id in 0..=u64::MAX,
        path in "\\PC{0,32}",
        version in 0..=u64::MAX,
        position in 0..=u32::MAX,
    ) {
        // Arrange
        let request = FindReferencesRequest { request_id: RequestId::new(request_id), path, version, position: Utf16Offset::new(position) };
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: FindReferencesRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
