//! Unit tests for [`DeclarationsTakenNotification`].

use std::num::NonZeroU32;

use proptest::prelude::*;

use crate::{DeclarationsTakenNotification, RequestId};

/// Covers GOTOALL-022.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let notification = DeclarationsTakenNotification { request_id: RequestId::new(3), batch_count: NonZeroU32::MIN };

    // Act
    let json = serde_json::to_string(&notification).expect("a notification always serializes");

    // Assert
    assert_eq!(json, r#"{"requestId":3,"batchCount":1}"#);
}

/// Covers GOTOALL-022.
#[test]
fn deserialize_when_json_does_not_fit_should_name_the_problem() {
    // Arrange
    let cases = [
        ("an unknown field", r#"{"requestId":3,"batchCount":1,"extra":1}"#, "extra"),
        ("no batch", r#"{"requestId":3,"batchCount":0}"#, "nonzero"),
        ("a missing count", r#"{"requestId":3}"#, "batchCount"),
        ("a missing request", r#"{"batchCount":1}"#, "requestId"),
    ];

    for (case, json, named) in cases {
        // Act
        let result = serde_json::from_str::<DeclarationsTakenNotification>(json);

        // Assert
        let error = result.expect_err("a notification that does not fit must be rejected");
        assert!(error.to_string().contains(named), "case: {case}, unexpected error: {error}");
    }
}

proptest! {
    /// Covers GOTOALL-022.
    #[test]
    fn deserialize_when_given_serialized_notification_should_return_the_same_notification(request_id in 0..=u64::MAX, batch_count in 1..=u32::MAX) {
        // Arrange
        let batch_count = NonZeroU32::new(batch_count).unwrap_or(NonZeroU32::MIN);
        let notification = DeclarationsTakenNotification { request_id: RequestId::new(request_id), batch_count };
        let json = serde_json::to_string(&notification).expect("a notification always serializes");

        // Act
        let round_tripped: DeclarationsTakenNotification = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, notification);
    }
}
