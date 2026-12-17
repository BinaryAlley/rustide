//! Unit tests for [`CancelRequestNotification`].

use proptest::prelude::*;

use crate::{CancelRequestNotification, RequestId};

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let notification = CancelRequestNotification { request_id: RequestId::new(9) };

    // Act
    let json = serde_json::to_string(&notification).expect("a notification always serializes");

    // Assert
    assert_eq!(json, r#"{"requestId":9}"#);
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<CancelRequestNotification>(r#"{"requestId":9,"extra":1}"#);

    // Assert
    let error = result.expect_err("a notification with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_notification_should_return_the_same_notification(request_id in 0..=u64::MAX) {
        // Arrange
        let notification = CancelRequestNotification { request_id: RequestId::new(request_id) };
        let json = serde_json::to_string(&notification).expect("a notification always serializes");

        // Act
        let round_tripped: CancelRequestNotification = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, notification);
    }
}
