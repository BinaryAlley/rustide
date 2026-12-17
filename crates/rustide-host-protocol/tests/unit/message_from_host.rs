//! Unit tests for [`MessageFromHost`].

use crate::{EvaluateProjectsResponse, EvaluationCompletion, HostReadyNotification, MessageFromHost, RequestId};

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let message = MessageFromHost::HostReadyNotification(HostReadyNotification { protocol_version: 1 });

    // Act
    let json = serde_json::to_string(&message).expect("a message always serializes");

    // Assert
    assert_eq!(json, r#"{"type":"hostReadyNotification","body":{"protocolVersion":1}}"#);
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<MessageFromHost>(r#"{"type":"hostReadyNotification","body":{"protocolVersion":1},"extra":1}"#);

    // Assert
    let error = result.expect_err("a message with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

#[test]
fn deserialize_when_given_serialized_message_should_return_the_same_message() {
    // Arrange
    let message =
        MessageFromHost::EvaluateProjectsResponse(EvaluateProjectsResponse { request_id: RequestId::new(8), completion: EvaluationCompletion::Cancelled });
    let json = serde_json::to_string(&message).expect("a message always serializes");

    // Act
    let round_tripped: MessageFromHost = serde_json::from_str(&json).expect("serialized output always deserializes");

    // Assert
    assert_eq!(round_tripped, message);
}
