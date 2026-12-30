//! Unit tests for [`FindCallersRequest`].

use proptest::{collection, prelude::*};

use crate::{FindCallersRequest, MessageToHost, RequestId, Utf16Offset};

/// Covers REFHINT-033.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let request = MessageToHost::FindCallersRequest(FindCallersRequest {
        request_id: RequestId::new(9),
        path: "C:/Sample/Shelf.cs".to_owned(),
        version: 4,
        position: Utf16Offset::new(13),
        project_paths: vec!["C:/Sample/Tests.csproj".to_owned()],
    });

    // Act
    let json = serde_json::to_string(&request).expect("a request always serializes");

    // Assert
    assert_eq!(
        json,
        r#"{"type":"findCallersRequest","body":{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"position":13,"projectPaths":["C:/Sample/Tests.csproj"]}}"#
    );
}

/// Covers REFHINT-033.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<FindCallersRequest>(r#"{"requestId":9,"path":"C:/a.cs","version":4,"position":0,"projectPaths":[],"extra":1}"#);

    // Assert
    let error = result.expect_err("a request with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

proptest! {
    /// Covers REFHINT-033.
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(
        request_id in 0..=u64::MAX,
        path in "\\PC{0,32}",
        version in 0..=u64::MAX,
        position in 0..=u32::MAX,
        project_paths in collection::vec("\\PC{0,16}", 0..=4),
    ) {
        // Arrange
        let request = FindCallersRequest { request_id: RequestId::new(request_id), path, version, position: Utf16Offset::new(position), project_paths };
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: FindCallersRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
