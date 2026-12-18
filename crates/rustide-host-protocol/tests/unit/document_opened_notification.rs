//! Unit tests for [`DocumentOpenedNotification`].

use proptest::prelude::*;

use crate::DocumentOpenedNotification;

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let notification = DocumentOpenedNotification { path: "C:/Sample/Shelf.cs".to_owned(), version: 3, text: "class Shelf { }\n".to_owned() };

    // Act
    let json = serde_json::to_string(&notification).expect("a notification always serializes");

    // Assert
    assert_eq!(json, r#"{"path":"C:/Sample/Shelf.cs","version":3,"text":"class Shelf { }\n"}"#);
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<DocumentOpenedNotification>(r#"{"path":"C:/a.cs","version":1,"text":"","extra":1}"#);

    // Assert
    let error = result.expect_err("a notification with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Act
    let result = serde_json::from_str::<DocumentOpenedNotification>(r#"{"path":"C:/a.cs","version":1}"#);

    // Assert
    let error = result.expect_err("a notification without its text must be rejected");
    assert!(error.to_string().contains("text"), "unexpected error: {error}");
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_notification_should_return_the_same_notification(path in "\\PC{0,32}", version in 0..=u64::MAX, text in "\\PC{0,64}") {
        // Arrange
        let notification = DocumentOpenedNotification { path, version, text };
        let json = serde_json::to_string(&notification).expect("a notification always serializes");

        // Act
        let round_tripped: DocumentOpenedNotification = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, notification);
    }
}
