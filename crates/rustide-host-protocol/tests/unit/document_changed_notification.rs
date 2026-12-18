//! Unit tests for [`DocumentChangedNotification`].

use proptest::{collection, prelude::*};

use crate::{DocumentChange, DocumentChangedNotification, Utf16Offset};

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let notification = DocumentChangedNotification {
        path: "C:/Sample/Shelf.cs".to_owned(),
        version: 5,
        changes: vec![
            DocumentChange { start: Utf16Offset::new(0), end: Utf16Offset::new(0), text: "// ".to_owned() },
            DocumentChange { start: Utf16Offset::new(6), end: Utf16Offset::new(8), text: String::new() },
        ],
    };

    // Act
    let json = serde_json::to_string(&notification).expect("a notification always serializes");

    // Assert
    assert_eq!(json, r#"{"path":"C:/Sample/Shelf.cs","version":5,"changes":[{"start":0,"end":0,"text":"// "},{"start":6,"end":8,"text":""}]}"#);
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<DocumentChangedNotification>(r#"{"path":"C:/a.cs","version":2,"changes":[],"extra":1}"#);

    // Assert
    let error = result.expect_err("a notification with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

#[test]
fn deserialize_when_a_change_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<DocumentChangedNotification>(r#"{"path":"C:/a.cs","version":2,"changes":[{"start":0,"end":0,"text":"","extra":1}]}"#);

    // Assert
    let error = result.expect_err("a change with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Act
    let result = serde_json::from_str::<DocumentChangedNotification>(r#"{"path":"C:/a.cs","version":2}"#);

    // Assert
    let error = result.expect_err("a notification without its changes must be rejected");
    assert!(error.to_string().contains("changes"), "unexpected error: {error}");
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_notification_should_return_the_same_notification(
        path in "\\PC{0,32}",
        version in 0..=u64::MAX,
        changes in collection::vec((0..=u32::MAX, 0..=u32::MAX, "\\PC{0,16}"), 0..=4),
    ) {
        // Arrange
        let changes = changes.into_iter().map(|(start, end, text)| DocumentChange { start: Utf16Offset::new(start), end: Utf16Offset::new(end), text }).collect();
        let notification = DocumentChangedNotification { path, version, changes };
        let json = serde_json::to_string(&notification).expect("a notification always serializes");

        // Act
        let round_tripped: DocumentChangedNotification = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, notification);
    }
}
