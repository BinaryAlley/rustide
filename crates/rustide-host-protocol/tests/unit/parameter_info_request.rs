//! Unit tests for [`ParameterInfoRequest`].

use proptest::{option, prelude::*};

use crate::{ParameterInfoRequest, RequestId, Utf16Offset};

/// Covers PARAMINFO-014.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let cases = [
        ("typed", Some('('), r#"{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"position":12,"typedCharacter":"("}"#),
        ("by command", None, r#"{"requestId":9,"path":"C:/Sample/Shelf.cs","version":4,"position":12,"typedCharacter":null}"#),
    ];

    for (case, typed_character, expected) in cases {
        let request = ParameterInfoRequest {
            request_id: RequestId::new(9),
            path: "C:/Sample/Shelf.cs".to_owned(),
            version: 4,
            position: Utf16Offset::new(12),
            typed_character,
        };

        // Act
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Assert
        assert_eq!(json, expected, "case: {case}");
    }
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<ParameterInfoRequest>(r#"{"requestId":9,"path":"C:/a.cs","version":4,"position":1,"typedCharacter":null,"extra":1}"#);

    // Assert
    let error = result.expect_err("a request with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(
        request_id in 0..=u64::MAX,
        path in "\\PC{0,32}",
        version in 0..=u64::MAX,
        position in 0..=u32::MAX,
        typed_character in option::of(any::<char>()),
    ) {
        // Arrange
        let request = ParameterInfoRequest { request_id: RequestId::new(request_id), path, version, position: Utf16Offset::new(position), typed_character };
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: ParameterInfoRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
