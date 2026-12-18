//! Unit tests for [`BuildStartedNotification`].

use crate::{BuildStartedNotification, RequestId};

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let notification = BuildStartedNotification {
        request_id: RequestId::new(3),
        configuration: "Debug".to_owned(),
        platform: "Any CPU".to_owned(),
        project_count: 12,
        started_at: "2026-12-18T14:03:27+01:00".to_owned(),
    };

    // Act
    let json = serde_json::to_string(&notification).expect("a notification always serializes");

    // Assert
    assert_eq!(json, r#"{"requestId":3,"configuration":"Debug","platform":"Any CPU","projectCount":12,"startedAt":"2026-12-18T14:03:27+01:00"}"#);
    assert_eq!(serde_json::from_str::<BuildStartedNotification>(&json).expect("serialized output always deserializes"), notification);
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<BuildStartedNotification>(
        r#"{"requestId":3,"configuration":"Debug","platform":"Any CPU","projectCount":12,"startedAt":"2026-12-18T14:03:27+01:00","extra":1}"#,
    );

    // Assert
    let error = result.expect_err("a notification with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}
