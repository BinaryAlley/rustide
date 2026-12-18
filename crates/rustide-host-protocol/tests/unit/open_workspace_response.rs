//! Unit tests for [`OpenWorkspaceResponse`].

use crate::{EvaluationCompletion, OpenWorkspaceResponse, RequestId};

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let cases = [
        (EvaluationCompletion::Completed, r#"{"requestId":6,"completion":{"kind":"completed"}}"#),
        (EvaluationCompletion::Cancelled, r#"{"requestId":6,"completion":{"kind":"cancelled"}}"#),
        (EvaluationCompletion::Failed { message: "no SDK".to_owned() }, r#"{"requestId":6,"completion":{"kind":"failed","message":"no SDK"}}"#),
    ];

    for (completion, expected) in cases {
        let response = OpenWorkspaceResponse { request_id: RequestId::new(6), completion };

        // Act
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Assert
        assert_eq!(json, expected);
    }
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Act
    let result = serde_json::from_str::<OpenWorkspaceResponse>(r#"{"requestId":6,"completion":{"kind":"completed"},"extra":1}"#);

    // Assert
    let error = result.expect_err("a response with an unknown field must be rejected");
    assert!(error.to_string().contains("extra"), "unexpected error: {error}");
}

#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Act
    let result = serde_json::from_str::<OpenWorkspaceResponse>(r#"{"requestId":6}"#);

    // Assert
    let error = result.expect_err("a response without its completion must be rejected");
    assert!(error.to_string().contains("completion"), "unexpected error: {error}");
}

#[test]
fn deserialize_when_given_serialized_response_should_return_the_same_response() {
    // Arrange
    let response = OpenWorkspaceResponse { request_id: RequestId::new(1), completion: EvaluationCompletion::Failed { message: "é𝄞".to_owned() } };
    let json = serde_json::to_string(&response).expect("a response always serializes");

    // Act
    let round_tripped: OpenWorkspaceResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

    // Assert
    assert_eq!(round_tripped, response);
}
