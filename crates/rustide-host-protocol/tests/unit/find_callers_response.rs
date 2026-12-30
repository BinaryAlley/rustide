//! Unit tests for [`FindCallersResponse`].

use proptest::{collection, prelude::*};

use crate::{CallingMethod, FindCallersOutcome, FindCallersResponse, MessageFromHost, RequestId};

/// Covers REFHINT-033.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let caller =
        CallingMethod { project_path: "C:/Sample/Tests.csproj".to_owned(), type_name: "Sample.ShelfTests".to_owned(), method_name: "Holds".to_owned() };
    let cases = [
        (
            FindCallersOutcome::Completed { callers: vec![caller] },
            r#"{"kind":"completed","callers":[{"projectPath":"C:/Sample/Tests.csproj","typeName":"Sample.ShelfTests","methodName":"Holds"}]}"#,
        ),
        (FindCallersOutcome::Cancelled, r#"{"kind":"cancelled"}"#),
        (FindCallersOutcome::Failed { message: "no".to_owned() }, r#"{"kind":"failed","message":"no"}"#),
    ];

    for (outcome, expected) in cases {
        // Act
        let message = MessageFromHost::FindCallersResponse(FindCallersResponse { request_id: RequestId::new(2), outcome });
        let json = serde_json::to_string(&message).expect("a response always serializes");

        // Assert
        assert_eq!(json, format!(r#"{{"type":"findCallersResponse","body":{{"requestId":2,"outcome":{expected}}}}}"#));
    }
}

/// Covers REFHINT-033.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let cases = [
        ("the response", r#"{"requestId":2,"outcome":{"kind":"cancelled"},"extra":1}"#),
        ("the outcome", r#"{"requestId":2,"outcome":{"kind":"completed","callers":[],"extra":1}}"#),
        ("a caller", r#"{"requestId":2,"outcome":{"kind":"completed","callers":[{"projectPath":"p","typeName":"t","methodName":"m","extra":1}]}}"#),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<FindCallersResponse>(json);

        // Assert
        let error = result.expect_err("a response with an unknown field must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}

proptest! {
    /// Covers REFHINT-033.
    #[test]
    fn deserialize_when_given_serialized_response_should_return_the_same_response(
        request_id in 0..=u64::MAX,
        names in collection::vec(("\\PC{0,16}", "\\PC{0,16}", "\\PC{0,16}"), 0..=4),
    ) {
        // Arrange
        let callers = names.into_iter().map(|(project_path, type_name, method_name)| CallingMethod { project_path, type_name, method_name }).collect();
        let response = FindCallersResponse { request_id: RequestId::new(request_id), outcome: FindCallersOutcome::Completed { callers } };
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Act
        let round_tripped: FindCallersResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, response);
    }
}
