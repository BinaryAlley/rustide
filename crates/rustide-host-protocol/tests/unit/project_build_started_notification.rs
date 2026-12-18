//! Unit tests for [`ProjectBuildStartedNotification`].

use crate::{BuildProject, ProjectBuildStartedNotification, ProjectNumber, RequestId};

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let notification = ProjectBuildStartedNotification {
        request_id: RequestId::new(3),
        project: BuildProject {
            number: ProjectNumber::new(1),
            path: "C:/Shop/Shop.Core/Shop.Core.csproj".to_owned(),
            configuration: Some("Debug".to_owned()),
            platform: Some("AnyCPU".to_owned()),
        },
    };

    // Act
    let json = serde_json::to_string(&notification).expect("a notification always serializes");

    // Assert
    assert_eq!(json, r#"{"requestId":3,"project":{"number":1,"path":"C:/Shop/Shop.Core/Shop.Core.csproj","configuration":"Debug","platform":"AnyCPU"}}"#);
    assert_eq!(serde_json::from_str::<ProjectBuildStartedNotification>(&json).expect("serialized output always deserializes"), notification);
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let cases = [
        ("on the notification", r#"{"requestId":3,"project":{"number":1,"path":"a","configuration":null,"platform":null},"extra":1}"#),
        ("on the project", r#"{"requestId":3,"project":{"number":1,"path":"a","configuration":null,"platform":null,"extra":1}}"#),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<ProjectBuildStartedNotification>(json);

        // Assert
        let error = result.expect_err("a notification with an unknown field must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}
