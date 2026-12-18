//! Unit tests for [`CompletionDescriptionRequest`].

use proptest::prelude::*;

use crate::{CompletionDescriptionRequest, RequestId};

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let request = CompletionDescriptionRequest { request_id: RequestId::new(9), path: "C:/Sample/Shelf.cs".to_owned(), entry_id: 12 };

    // Act
    let json = serde_json::to_string(&request).expect("a request always serializes");

    // Assert
    assert_eq!(json, r#"{"requestId":9,"path":"C:/Sample/Shelf.cs","entryId":12}"#);
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<CompletionDescriptionRequest>(r#"{"requestId":9,"path":"C:/a.cs","entryId":12,"extra":1}"#);

    // Assert
    let error = result.expect_err("a request with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Act
    let result = serde_json::from_str::<CompletionDescriptionRequest>(r#"{"requestId":9,"path":"C:/a.cs"}"#);

    // Assert
    let error = result.expect_err("a request without its entry must be rejected");
    assert!(error.to_string().contains("entryId"), "unexpected error: {error}");
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(request_id in 0..=u64::MAX, path in "\\PC{0,32}", entry_id in 0..=u32::MAX) {
        // Arrange
        let request = CompletionDescriptionRequest { request_id: RequestId::new(request_id), path, entry_id };
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: CompletionDescriptionRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
