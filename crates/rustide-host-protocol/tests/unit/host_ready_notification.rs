//! Unit tests for [`HostReadyNotification`].

use proptest::prelude::*;

use crate::HostReadyNotification;

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let notification = HostReadyNotification { protocol_version: 1 };

    // Act
    let json = serde_json::to_string(&notification).expect("a notification always serializes");

    // Assert
    assert_eq!(json, r#"{"protocolVersion":1}"#);
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<HostReadyNotification>(r#"{"protocolVersion":1,"extra":true}"#);

    // Assert
    let error = result.expect_err("a notification with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_notification_should_return_the_same_notification(protocol_version in 0..=u32::MAX) {
        // Arrange
        let notification = HostReadyNotification { protocol_version };
        let json = serde_json::to_string(&notification).expect("a notification always serializes");

        // Act
        let round_tripped: HostReadyNotification = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, notification);
    }
}
