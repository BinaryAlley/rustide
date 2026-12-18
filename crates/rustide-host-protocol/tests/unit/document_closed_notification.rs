//! Unit tests for [`DocumentClosedNotification`].

use proptest::prelude::*;

use crate::DocumentClosedNotification;

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let notification = DocumentClosedNotification { path: "C:/Sample/Shelf.cs".to_owned() };

    // Act
    let json = serde_json::to_string(&notification).expect("a notification always serializes");

    // Assert
    assert_eq!(json, r#"{"path":"C:/Sample/Shelf.cs"}"#);
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<DocumentClosedNotification>(r#"{"path":"C:/a.cs","extra":1}"#);

    // Assert
    let error = result.expect_err("a notification with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Act
    let result = serde_json::from_str::<DocumentClosedNotification>("{}");

    // Assert
    let error = result.expect_err("a notification without its path must be rejected");
    assert!(error.to_string().contains("path"), "unexpected error: {error}");
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_notification_should_return_the_same_notification(path in "\\PC{0,64}") {
        // Arrange
        let notification = DocumentClosedNotification { path };
        let json = serde_json::to_string(&notification).expect("a notification always serializes");

        // Act
        let round_tripped: DocumentClosedNotification = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, notification);
    }
}
