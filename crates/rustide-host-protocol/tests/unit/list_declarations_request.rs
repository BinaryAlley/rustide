//! Unit tests for [`ListDeclarationsRequest`].

use proptest::prelude::*;

use crate::{ListDeclarationsRequest, RequestId};

/// Covers GOTOALL-022.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let cases = [(None, r#"{"requestId":3,"knownRevision":null}"#), (Some(u64::MAX), r#"{"requestId":3,"knownRevision":18446744073709551615}"#)];

    for (known_revision, expected) in cases {
        let request = ListDeclarationsRequest { request_id: RequestId::new(3), known_revision };

        // Act
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Assert
        assert_eq!(json, expected);
    }
}

/// Covers GOTOALL-022.
#[test]
fn deserialize_when_json_does_not_fit_should_name_the_problem() {
    // Arrange
    let cases = [
        ("an unknown field", r#"{"requestId":3,"knownRevision":null,"extra":1}"#, "extra"),
        ("a missing request", r#"{"knownRevision":1}"#, "requestId"),
        ("a negative revision", r#"{"requestId":3,"knownRevision":-1}"#, "-1"),
    ];

    for (case, json, named) in cases {
        // Act
        let result = serde_json::from_str::<ListDeclarationsRequest>(json);

        // Assert
        let error = result.expect_err("a request that does not fit must be rejected");
        assert!(error.to_string().contains(named), "case: {case}, unexpected error: {error}");
    }
}

proptest! {
    /// Covers GOTOALL-022.
    #[test]
    fn deserialize_when_given_serialized_request_should_return_the_same_request(request_id in 0..=u64::MAX, known_revision in any::<Option<u64>>()) {
        // Arrange
        let request = ListDeclarationsRequest { request_id: RequestId::new(request_id), known_revision };
        let json = serde_json::to_string(&request).expect("a request always serializes");

        // Act
        let round_tripped: ListDeclarationsRequest = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, request);
    }
}
