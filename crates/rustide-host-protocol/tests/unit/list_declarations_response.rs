//! Unit tests for [`ListDeclarationsResponse`].

use proptest::prelude::*;

use crate::{ListDeclarationsOutcome, ListDeclarationsResponse, RequestId};

/// Covers GOTOALL-022.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let cases = [
        (ListDeclarationsOutcome::Completed { revision: 5, is_whole: true }, r#"{"requestId":9,"outcome":{"kind":"completed","revision":5,"isWhole":true}}"#),
        (
            ListDeclarationsOutcome::Completed { revision: u64::MAX, is_whole: false },
            r#"{"requestId":9,"outcome":{"kind":"completed","revision":18446744073709551615,"isWhole":false}}"#,
        ),
        (ListDeclarationsOutcome::Cancelled, r#"{"requestId":9,"outcome":{"kind":"cancelled"}}"#),
        (ListDeclarationsOutcome::Failed { message: "no list".to_owned() }, r#"{"requestId":9,"outcome":{"kind":"failed","message":"no list"}}"#),
    ];

    for (outcome, expected) in cases {
        let response = ListDeclarationsResponse { request_id: RequestId::new(9), outcome };

        // Act
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Assert
        assert_eq!(json, expected);
    }
}

/// Covers GOTOALL-022.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let cases = [
        ("in the response", r#"{"requestId":9,"outcome":{"kind":"failed","message":"m"},"extra":1}"#),
        ("in a completed outcome", r#"{"requestId":9,"outcome":{"kind":"completed","revision":1,"isWhole":false,"extra":1}}"#),
        ("in a failed outcome", r#"{"requestId":9,"outcome":{"kind":"failed","message":"m","extra":1}}"#),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<ListDeclarationsResponse>(json);

        // Assert
        let error = result.expect_err("a response with an unknown field must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}

/// Returns a strategy for any outcome of a request.
fn outcome() -> impl Strategy<Value = ListDeclarationsOutcome> {
    prop_oneof![
        (any::<u64>(), any::<bool>()).prop_map(|(revision, is_whole)| ListDeclarationsOutcome::Completed { revision, is_whole }),
        Just(ListDeclarationsOutcome::Cancelled),
        "\\PC{0,32}".prop_map(|message| ListDeclarationsOutcome::Failed { message }),
    ]
}

proptest! {
    /// Covers GOTOALL-022.
    #[test]
    fn deserialize_when_given_serialized_response_should_return_the_same_response(request_id in 0..=u64::MAX, outcome in outcome()) {
        // Arrange
        let response = ListDeclarationsResponse { request_id: RequestId::new(request_id), outcome };
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Act
        let round_tripped: ListDeclarationsResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, response);
    }
}
