//! Unit tests for [`WorkspaceClosedNotification`].

use crate::WorkspaceClosedNotification;

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Act
    let json = serde_json::to_string(&WorkspaceClosedNotification {}).expect("a notification always serializes");

    // Assert
    assert_eq!(json, "{}");
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<WorkspaceClosedNotification>(r#"{"extra":1}"#);

    // Assert
    let error = result.expect_err("a notification with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

#[test]
fn deserialize_when_given_serialized_notification_should_return_the_same_notification() {
    // Arrange
    let notification = WorkspaceClosedNotification {};
    let json = serde_json::to_string(&notification).expect("a notification always serializes");

    // Act
    let round_tripped: WorkspaceClosedNotification = serde_json::from_str(&json).expect("serialized output always deserializes");

    // Assert
    assert_eq!(round_tripped, notification);
}
