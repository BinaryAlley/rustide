//! Unit tests for [`ProjectCreationPlannedNotification`].

use proptest::{collection, prelude::*};

use crate::{ProjectCreationPlannedNotification, RequestId};

/// The JSON of a plan with two files in two folders.
const EXAMPLE: &str = r#"{"requestId":3,"files":["C:/Water/Water.slnx","C:/Water/Café/Café.csproj"],"folders":["C:/Water","C:/Water/Café"]}"#;

/// Returns the plan [`EXAMPLE`] is the JSON of.
fn example() -> ProjectCreationPlannedNotification {
    ProjectCreationPlannedNotification {
        request_id: RequestId::new(3),
        files: vec!["C:/Water/Water.slnx".to_owned(), "C:/Water/Café/Café.csproj".to_owned()],
        folders: vec!["C:/Water".to_owned(), "C:/Water/Café".to_owned()],
    }
}

/// Covers NEWPROJ-084: the files and the folders in their order; there can be no new folder.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let without_folders = ProjectCreationPlannedNotification { folders: Vec::new(), ..example() };
    let cases = [("new folders", example(), EXAMPLE.to_owned()), ("no new folder", without_folders, EXAMPLE.replace(r#"["C:/Water","C:/Water/Café"]"#, "[]"))];

    for (case, notification, expected) in cases {
        // Act
        let json = serde_json::to_string(&notification).expect("a notification always serializes");

        // Assert
        assert_eq!(json, expected, "case: {case}");
        assert_eq!(serde_json::from_str::<ProjectCreationPlannedNotification>(&json).expect("serialized output always deserializes"), notification);
    }
}

/// Covers NEWPROJ-084.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<ProjectCreationPlannedNotification>(r#"{"requestId":3,"files":[],"folders":[],"extra":1}"#);

    // Assert
    let error = result.expect_err("a notification with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

/// Covers NEWPROJ-084: each field holds what the spec says and nothing else, and none is missing.
#[test]
fn deserialize_when_a_field_is_missing_or_has_the_wrong_type_should_fail() {
    // Arrange
    let cases = [
        ("no request id", r#"{"files":[],"folders":[]}"#),
        ("no files", r#"{"requestId":3,"folders":[]}"#),
        ("no folders", r#"{"requestId":3,"files":[]}"#),
        ("files that are null", r#"{"requestId":3,"files":null,"folders":[]}"#),
        ("a file that is null", r#"{"requestId":3,"files":["a",null],"folders":[]}"#),
        ("a folder that is a number", r#"{"requestId":3,"files":[],"folders":[1]}"#),
        ("folders that are one text", r#"{"requestId":3,"files":[],"folders":"C:/Water"}"#),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<ProjectCreationPlannedNotification>(json);

        // Assert
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

proptest! {
    /// Covers NEWPROJ-084.
    #[test]
    fn deserialize_when_given_serialized_notification_should_return_the_same_notification(
        request_id in 0..=u64::MAX,
        files in collection::vec("\\PC{0,32}", 0..=4),
        folders in collection::vec("\\PC{0,32}", 0..=4),
    ) {
        // Arrange
        let notification = ProjectCreationPlannedNotification { request_id: RequestId::new(request_id), files, folders };
        let json = serde_json::to_string(&notification).expect("a notification always serializes");

        // Act
        let round_tripped: ProjectCreationPlannedNotification = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, notification);
    }
}
