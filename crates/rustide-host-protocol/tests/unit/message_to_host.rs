//! Unit tests for [`MessageToHost`].

use crate::{CancelRequestNotification, EvaluateProjectsRequest, MessageToHost, RequestId};

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let message = MessageToHost::CancelRequestNotification(CancelRequestNotification { request_id: RequestId::new(2) });

    // Act
    let json = serde_json::to_string(&message).expect("a message always serializes");

    // Assert
    assert_eq!(json, r#"{"type":"cancelRequestNotification","body":{"requestId":2}}"#);
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<MessageToHost>(r#"{"type":"cancelRequestNotification","body":{"requestId":2},"extra":1}"#);

    // Assert
    let error = result.expect_err("a message with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

#[test]
fn deserialize_when_given_serialized_message_should_return_the_same_message() {
    // Arrange
    let message = MessageToHost::EvaluateProjectsRequest(EvaluateProjectsRequest {
        request_id: RequestId::new(1),
        solution_folder: "C:/".to_owned(),
        project_paths: vec!["a.csproj".to_owned()],
    });
    let json = serde_json::to_string(&message).expect("a message always serializes");

    // Act
    let round_tripped: MessageToHost = serde_json::from_str(&json).expect("serialized output always deserializes");

    // Assert
    assert_eq!(round_tripped, message);
}
