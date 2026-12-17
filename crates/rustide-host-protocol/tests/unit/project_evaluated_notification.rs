//! Unit tests for [`ProjectEvaluatedNotification`].

use crate::{ProjectEvaluatedNotification, ProjectEvaluationOutcome, RequestId};

#[test]
fn serialize_when_evaluation_failed_should_produce_the_wire_format() {
    // Arrange
    let notification = ProjectEvaluatedNotification {
        request_id: RequestId::new(4),
        project_path: "C:/Sample/Sample.App.csproj".to_owned(),
        outcome: ProjectEvaluationOutcome::Failed { message: "the SDK was not found".to_owned() },
    };

    // Act
    let json = serde_json::to_string(&notification).expect("a notification always serializes");

    // Assert
    assert_eq!(json, r#"{"requestId":4,"projectPath":"C:/Sample/Sample.App.csproj","outcome":{"kind":"failed","message":"the SDK was not found"}}"#);
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let cases = [
        ("on the notification", r#"{"requestId":4,"projectPath":"a","outcome":{"kind":"failed","message":"m"},"extra":1}"#),
        ("on the outcome", r#"{"requestId":4,"projectPath":"a","outcome":{"kind":"failed","message":"m","extra":1}}"#),
        ("an unknown outcome kind", r#"{"requestId":4,"projectPath":"a","outcome":{"kind":"extra"}}"#),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<ProjectEvaluatedNotification>(json);

        // Assert
        let error = result.expect_err("a notification with an unknown field must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}

#[test]
fn deserialize_when_given_serialized_notification_should_return_the_same_notification() {
    // Arrange
    let notification = ProjectEvaluatedNotification {
        request_id: RequestId::new(u64::MAX),
        project_path: "C:/Sample/Sample.App.csproj".to_owned(),
        outcome: ProjectEvaluationOutcome::Failed { message: "line one\nline two".to_owned() },
    };
    let json = serde_json::to_string(&notification).expect("a notification always serializes");

    // Act
    let round_tripped: ProjectEvaluatedNotification = serde_json::from_str(&json).expect("serialized output always deserializes");

    // Assert
    assert_eq!(round_tripped, notification);
}
