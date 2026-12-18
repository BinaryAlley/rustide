//! Unit tests for [`CompletionDescriptionResponse`].

use proptest::{collection, option, prelude::*};

use crate::{CompletionDescriptionOutcome, CompletionDescriptionResponse, DescriptionPart, RequestId};

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let described = CompletionDescriptionOutcome::Described {
        parts: vec![
            DescriptionPart { text: "void".to_owned(), classification: Some("keyword".to_owned()) },
            DescriptionPart { text: " ".to_owned(), classification: None },
            DescriptionPart { text: "Plot".to_owned(), classification: Some("type.class".to_owned()) },
            DescriptionPart { text: "\nWaters the plot é𝄞.".to_owned(), classification: None },
        ],
    };
    let cases = [
        (
            "described",
            described,
            concat!(
                r#"{"requestId":9,"outcome":{"kind":"described","parts":[{"text":"void","classification":"keyword"},"#,
                r#"{"text":" ","classification":null},{"text":"Plot","classification":"type.class"},"#,
                r#"{"text":"\nWaters the plot é𝄞.","classification":null}]}}"#,
            ),
        ),
        (
            "described without parts",
            CompletionDescriptionOutcome::Described { parts: Vec::new() },
            r#"{"requestId":9,"outcome":{"kind":"described","parts":[]}}"#,
        ),
        ("cancelled", CompletionDescriptionOutcome::Cancelled, r#"{"requestId":9,"outcome":{"kind":"cancelled"}}"#),
        (
            "failed",
            CompletionDescriptionOutcome::Failed { message: "no symbol".to_owned() },
            r#"{"requestId":9,"outcome":{"kind":"failed","message":"no symbol"}}"#,
        ),
    ];

    for (case, outcome, expected) in cases {
        let response = CompletionDescriptionResponse { request_id: RequestId::new(9), outcome };

        // Act
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Assert
        assert_eq!(json, expected, "case: {case}");
    }
}

#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let cases = [
        ("in the response", r#"{"requestId":9,"outcome":{"kind":"failed","message":"m"},"extra":1}"#),
        ("in a failed outcome", r#"{"requestId":9,"outcome":{"kind":"failed","message":"m","extra":1}}"#),
        ("in a described outcome", r#"{"requestId":9,"outcome":{"kind":"described","parts":[],"extra":1}}"#),
        ("in a part", r#"{"requestId":9,"outcome":{"kind":"described","parts":[{"text":"a","classification":null,"extra":1}]}}"#),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<CompletionDescriptionResponse>(json);

        // Assert
        let error = result.expect_err("a response with an unknown field must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}

#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Arrange
    let cases = [
        ("the outcome", r#"{"requestId":9}"#, "outcome"),
        ("the parts of a described outcome", r#"{"requestId":9,"outcome":{"kind":"described"}}"#, "parts"),
        ("the message of a failed outcome", r#"{"requestId":9,"outcome":{"kind":"failed"}}"#, "message"),
        ("the text of a part", r#"{"requestId":9,"outcome":{"kind":"described","parts":[{"classification":null}]}}"#, "text"),
    ];

    for (case, json, field) in cases {
        // Act
        let result = serde_json::from_str::<CompletionDescriptionResponse>(json);

        // Assert
        let error = result.expect_err("a response without a required field must be rejected");
        assert!(error.to_string().contains(field), "case: {case}, unexpected error: {error}");
    }
}

#[test]
fn deserialize_when_outcome_kind_is_unknown_should_fail() {
    // Act
    let result = serde_json::from_str::<CompletionDescriptionResponse>(r#"{"requestId":9,"outcome":{"kind":"guessed"}}"#);

    // Assert
    let error = result.expect_err("an outcome of an unknown kind must be rejected");
    assert!(error.to_string().contains("guessed"), "unexpected error: {error}");
}

/// Returns a strategy for any outcome of a description request.
fn outcome() -> impl Strategy<Value = CompletionDescriptionOutcome> {
    prop_oneof![
        collection::vec(("\\PC{0,24}", option::of("[a-z.-]{1,24}")), 0..=6).prop_map(|parts| CompletionDescriptionOutcome::Described {
            parts: parts.into_iter().map(|(text, classification)| DescriptionPart { text, classification }).collect(),
        }),
        Just(CompletionDescriptionOutcome::Cancelled),
        "\\PC{0,32}".prop_map(|message| CompletionDescriptionOutcome::Failed { message }),
    ]
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_response_should_return_the_same_response(request_id in 0..=u64::MAX, outcome in outcome()) {
        // Arrange
        let response = CompletionDescriptionResponse { request_id: RequestId::new(request_id), outcome };
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Act
        let round_tripped: CompletionDescriptionResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, response);
    }
}
