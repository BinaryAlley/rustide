//! Unit tests for [`FindReferencesResponse`].

use proptest::prelude::*;

use crate::{FindReferencesOutcome, FindReferencesResponse, RequestId};

/// Covers FINDREF-027.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let cases = [
        (
            FindReferencesOutcome::Completed { symbol: "Shelf".to_owned(), has_more: true },
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"Shelf","hasMore":true}}"#,
        ),
        (
            FindReferencesOutcome::Completed { symbol: String::new(), has_more: false },
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"","hasMore":false}}"#,
        ),
        (FindReferencesOutcome::Cancelled, r#"{"requestId":9,"outcome":{"kind":"cancelled"}}"#),
        (FindReferencesOutcome::Failed { message: "no search".to_owned() }, r#"{"requestId":9,"outcome":{"kind":"failed","message":"no search"}}"#),
    ];

    for (outcome, expected) in cases {
        let response = FindReferencesResponse { request_id: RequestId::new(9), outcome };

        // Act
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Assert
        assert_eq!(json, expected);
    }
}

/// Covers FINDREF-027.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let cases = [
        ("in the response", r#"{"requestId":9,"outcome":{"kind":"failed","message":"m"},"extra":1}"#),
        ("in a completed outcome", r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"a","hasMore":false,"extra":1}}"#),
        ("in a failed outcome", r#"{"requestId":9,"outcome":{"kind":"failed","message":"m","extra":1}}"#),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<FindReferencesResponse>(json);

        // Assert
        let error = result.expect_err("a response with an unknown field must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}

/// Returns a strategy for any outcome of a search.
fn outcome() -> impl Strategy<Value = FindReferencesOutcome> {
    prop_oneof![
        ("\\PC{0,32}", any::<bool>()).prop_map(|(symbol, has_more)| FindReferencesOutcome::Completed { symbol, has_more }),
        Just(FindReferencesOutcome::Cancelled),
        "\\PC{0,32}".prop_map(|message| FindReferencesOutcome::Failed { message }),
    ]
}

proptest! {
    /// Covers FINDREF-027.
    #[test]
    fn deserialize_when_given_serialized_response_should_return_the_same_response(request_id in 0..=u64::MAX, outcome in outcome()) {
        // Arrange
        let response = FindReferencesResponse { request_id: RequestId::new(request_id), outcome };
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Act
        let round_tripped: FindReferencesResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, response);
    }
}
