//! Unit tests for [`ListPackageFilesRequest`].

use proptest::{option, prelude::*};

use crate::{ListPackageFilesRequest, RequestId};

/// Covers OPTNUGET-012: without a solution the folder is `null`, and it is always there.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    let cases = [(Some("C:/Café/Water".to_owned()), r#"{"requestId":3,"folder":"C:/Café/Water"}"#), (None, r#"{"requestId":3,"folder":null}"#)];
    for (folder, expected) in cases {
        // Arrange
        let request = ListPackageFilesRequest { request_id: RequestId::new(3), folder };

        // Act
        let json = serde_json::to_string(&request).expect("a message always serializes");

        // Assert
        assert_eq!(json, expected);
    }
}

/// Covers OPTNUGET-012.
#[test]
fn deserialize_when_a_field_is_unknown_or_missing_should_fail() {
    for (json, field) in [(r#"{"requestId":3,"folder":null,"extra":1}"#, "extra"), (r#"{"folder":null}"#, "requestId"), (r#"{"requestId":3}"#, "folder")] {
        // Act
        let result = serde_json::from_str::<ListPackageFilesRequest>(json);

        // Assert
        let error = result.expect_err("a message with other fields must be rejected");
        assert!(error.to_string().contains(field), "unexpected error: {error}");
    }
}

proptest! {
    /// Covers OPTNUGET-012.
    #[test]
    fn deserialize_when_given_a_serialized_value_should_return_the_same_value(request_id in 0..=u64::MAX, folder in option::of("\\PC{0,32}")) {
        // Arrange
        let request = ListPackageFilesRequest { request_id: RequestId::new(request_id), folder };
        let json = serde_json::to_string(&request).expect("a message always serializes");

        // Act
        let round_tripped: ListPackageFilesRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
