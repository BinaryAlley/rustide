//! Unit tests for [`SourceFilesChangedNotification`].

use proptest::{collection, prelude::*};

use crate::SourceFilesChangedNotification;

/// Covers DIAG-044: the body has only the paths, also when there are none.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let cases = [
        (vec!["C:/Sample/Order.cs".to_owned(), "C:/Sample/Models/Café.cs".to_owned()], r#"{"paths":["C:/Sample/Order.cs","C:/Sample/Models/Café.cs"]}"#),
        (Vec::new(), r#"{"paths":[]}"#),
    ];

    for (paths, expected) in cases {
        // Act
        let json = serde_json::to_string(&SourceFilesChangedNotification { paths }).expect("a notification always serializes");

        // Assert
        assert_eq!(json, expected);
    }
}

/// Covers DIAG-044: what is not a list of paths is refused, and what is refused is named.
#[test]
fn deserialize_when_the_json_is_not_that_of_the_notification_should_fail() {
    // Arrange
    let cases = [
        ("an unknown field", r#"{"paths":[],"extra":1}"#, "extra"),
        ("no paths", "{}", "paths"),
        ("a null", r#"{"paths":["C:/a.cs",null]}"#, "null"),
        ("a number", r#"{"paths":[7]}"#, "integer"),
        ("one path without a list", r#"{"paths":"C:/a.cs"}"#, "sequence"),
    ];

    for (test_case, json, named) in cases {
        // Act
        let result = serde_json::from_str::<SourceFilesChangedNotification>(json);

        // Assert
        let error = result.expect_err(test_case);
        assert!(error.to_string().contains(named), "{test_case}: unexpected error: {error}");
    }
}

/// Covers DIAG-044: the limit that both sides keep to.
#[test]
fn maximum_path_count_when_read_should_be_that_of_the_specification() {
    // Act
    let count = SourceFilesChangedNotification::MAXIMUM_PATH_COUNT;

    // Assert
    assert_eq!(count, 1_000);
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_notification_should_return_the_same_notification(paths in collection::vec("\\PC{0,32}", 0..=4)) {
        // Arrange
        let notification = SourceFilesChangedNotification { paths };
        let json = serde_json::to_string(&notification).expect("a notification always serializes");

        // Act
        let round_tripped: SourceFilesChangedNotification = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, notification);
    }
}
