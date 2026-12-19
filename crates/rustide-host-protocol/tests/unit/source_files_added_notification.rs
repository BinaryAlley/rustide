//! Unit tests for [`SourceFilesAddedNotification`].

use proptest::{collection, prelude::*};

use crate::SourceFilesAddedNotification;

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let notification = SourceFilesAddedNotification {
        project_path: "C:/Sample/Sample.csproj".to_owned(),
        paths: vec!["C:/Sample/Order.cs".to_owned(), "C:/Sample/Models/Café.cs".to_owned()],
    };

    // Act
    let json = serde_json::to_string(&notification).expect("a notification always serializes");

    // Assert
    assert_eq!(json, r#"{"projectPath":"C:/Sample/Sample.csproj","paths":["C:/Sample/Order.cs","C:/Sample/Models/Café.cs"]}"#);
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<SourceFilesAddedNotification>(r#"{"projectPath":"C:/a.csproj","paths":[],"extra":1}"#);

    // Assert
    let error = result.expect_err("a notification with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_notification_should_return_the_same_notification(
        project_path in "\\PC{0,32}",
        paths in collection::vec("\\PC{0,32}", 0..=4),
    ) {
        // Arrange
        let notification = SourceFilesAddedNotification { project_path, paths };
        let json = serde_json::to_string(&notification).expect("a notification always serializes");

        // Act
        let round_tripped: SourceFilesAddedNotification = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, notification);
    }
}
