//! Unit tests for [`CountReferencesResponse`].

use proptest::{option, prelude::*};

use crate::{CountReferencesOutcome, CountReferencesResponse, RequestId};

/// Covers REFHINT-030.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let cases = [
        (
            "completed",
            CountReferencesOutcome::Completed { count: Some(99), has_more: true },
            r#"{"requestId":9,"outcome":{"kind":"completed","count":99,"hasMore":true}}"#,
        ),
        (
            "completed where nothing is declared",
            CountReferencesOutcome::Completed { count: None, has_more: false },
            r#"{"requestId":9,"outcome":{"kind":"completed","count":null,"hasMore":false}}"#,
        ),
        ("cancelled", CountReferencesOutcome::Cancelled, r#"{"requestId":9,"outcome":{"kind":"cancelled"}}"#),
        (
            "failed",
            CountReferencesOutcome::Failed { message: "no compilation".to_owned() },
            r#"{"requestId":9,"outcome":{"kind":"failed","message":"no compilation"}}"#,
        ),
    ];

    for (case, outcome, expected) in cases {
        let response = CountReferencesResponse { request_id: RequestId::new(9), outcome };

        // Act
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Assert
        assert_eq!(json, expected, "case: {case}");
    }
}

/// Covers REFHINT-030.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let cases = [
        ("in the response", r#"{"requestId":9,"outcome":{"kind":"cancelled"},"extra":1}"#),
        ("in a completed outcome", r#"{"requestId":9,"outcome":{"kind":"completed","count":1,"hasMore":false,"extra":1}}"#),
        ("in a failed outcome", r#"{"requestId":9,"outcome":{"kind":"failed","message":"m","extra":1}}"#),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<CountReferencesResponse>(json);

        // Assert
        let error = result.expect_err("a response with an unknown field must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}

/// Covers REFHINT-030.
#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Arrange
    let cases = [
        ("the outcome", r#"{"requestId":9}"#, "outcome"),
        ("whether a completed outcome has more", r#"{"requestId":9,"outcome":{"kind":"completed","count":1}}"#, "hasMore"),
        ("the message of a failed outcome", r#"{"requestId":9,"outcome":{"kind":"failed"}}"#, "message"),
    ];

    for (case, json, field) in cases {
        // Act
        let result = serde_json::from_str::<CountReferencesResponse>(json);

        // Assert
        let error = result.expect_err("a response without a required field must be rejected");
        assert!(error.to_string().contains(field), "case: {case}, unexpected error: {error}");
    }
}

/// Covers REFHINT-030.
#[test]
fn deserialize_when_a_value_is_not_what_the_protocol_defines_should_fail() {
    // Arrange
    let cases = [
        ("an unknown kind", r#"{"requestId":9,"outcome":{"kind":"guessed"}}"#),
        ("a negative count", r#"{"requestId":9,"outcome":{"kind":"completed","count":-1,"hasMore":false}}"#),
        ("a count past 32 bits", r#"{"requestId":9,"outcome":{"kind":"completed","count":4294967296,"hasMore":false}}"#),
        ("a count as text", r#"{"requestId":9,"outcome":{"kind":"completed","count":"1","hasMore":false}}"#),
        ("more as a number", r#"{"requestId":9,"outcome":{"kind":"completed","count":1,"hasMore":1}}"#),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<CountReferencesResponse>(json);

        // Assert
        assert!(result.is_err(), "case: {case}, unexpected result: {result:?}");
    }
}

/// Returns a strategy for any outcome of a request to count references.
fn outcome() -> impl Strategy<Value = CountReferencesOutcome> {
    prop_oneof![
        (option::of(0..=u32::MAX), any::<bool>()).prop_map(|(count, has_more)| CountReferencesOutcome::Completed { count, has_more }),
        Just(CountReferencesOutcome::Cancelled),
        "\\PC{0,32}".prop_map(|message| CountReferencesOutcome::Failed { message }),
    ]
}

proptest! {
    /// Covers REFHINT-030.
    #[test]
    fn deserialize_when_given_serialized_response_should_return_the_same_response(request_id in 0..=u64::MAX, outcome in outcome()) {
        // Arrange
        let response = CountReferencesResponse { request_id: RequestId::new(request_id), outcome };
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Act
        let round_tripped: CountReferencesResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, response);
    }
}
