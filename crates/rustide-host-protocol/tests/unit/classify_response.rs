//! Unit tests for [`ClassifyResponse`].

use proptest::{collection, prelude::*};

use crate::{ClassifiedRange, ClassifyOutcome, ClassifyResponse, RequestId, Utf16Offset};

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let classified = ClassifyOutcome::Classified {
        ranges: vec![
            ClassifiedRange { start: Utf16Offset::new(6), length: 5, classification: "type.class".to_owned() },
            ClassifiedRange { start: Utf16Offset::new(14), length: 3, classification: "method".to_owned() },
        ],
    };
    let cases = [
        (
            "classified",
            classified,
            r#"{"requestId":9,"outcome":{"kind":"classified","ranges":[{"start":6,"length":5,"classification":"type.class"},{"start":14,"length":3,"classification":"method"}]}}"#,
        ),
        ("classified without ranges", ClassifyOutcome::Classified { ranges: Vec::new() }, r#"{"requestId":9,"outcome":{"kind":"classified","ranges":[]}}"#),
        ("cancelled", ClassifyOutcome::Cancelled, r#"{"requestId":9,"outcome":{"kind":"cancelled"}}"#),
        (
            "failed",
            ClassifyOutcome::Failed { message: "no compilation".to_owned() },
            r#"{"requestId":9,"outcome":{"kind":"failed","message":"no compilation"}}"#,
        ),
    ];

    for (case, outcome, expected) in cases {
        let response = ClassifyResponse { request_id: RequestId::new(9), outcome };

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
        ("in the response", r#"{"requestId":9,"outcome":{"kind":"cancelled"},"extra":1}"#),
        ("in the outcome", r#"{"requestId":9,"outcome":{"kind":"failed","message":"m","extra":1}}"#),
        ("in a range", r#"{"requestId":9,"outcome":{"kind":"classified","ranges":[{"start":0,"length":1,"classification":"keyword","extra":1}]}}"#),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<ClassifyResponse>(json);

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
        ("the ranges of a classified outcome", r#"{"requestId":9,"outcome":{"kind":"classified"}}"#, "ranges"),
        ("the message of a failed outcome", r#"{"requestId":9,"outcome":{"kind":"failed"}}"#, "message"),
        ("the length of a range", r#"{"requestId":9,"outcome":{"kind":"classified","ranges":[{"start":0,"classification":"keyword"}]}}"#, "length"),
    ];

    for (case, json, field) in cases {
        // Act
        let result = serde_json::from_str::<ClassifyResponse>(json);

        // Assert
        let error = result.expect_err("a response without a required field must be rejected");
        assert!(error.to_string().contains(field), "case: {case}, unexpected error: {error}");
    }
}

#[test]
fn deserialize_when_outcome_kind_is_unknown_should_fail() {
    // Act
    let result = serde_json::from_str::<ClassifyResponse>(r#"{"requestId":9,"outcome":{"kind":"guessed"}}"#);

    // Assert
    let error = result.expect_err("an outcome of an unknown kind must be rejected");
    assert!(error.to_string().contains("guessed"), "unexpected error: {error}");
}

/// Returns a strategy for any outcome of a classify request.
fn outcome() -> impl Strategy<Value = ClassifyOutcome> {
    prop_oneof![
        collection::vec((0..=u32::MAX, 0..=u32::MAX, "[a-z.-]{1,24}"), 0..=4).prop_map(|ranges| ClassifyOutcome::Classified {
            ranges: ranges
                .into_iter()
                .map(|(start, length, classification)| ClassifiedRange { start: Utf16Offset::new(start), length, classification })
                .collect(),
        }),
        Just(ClassifyOutcome::Cancelled),
        "\\PC{0,32}".prop_map(|message| ClassifyOutcome::Failed { message }),
    ]
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_response_should_return_the_same_response(request_id in 0..=u64::MAX, outcome in outcome()) {
        // Arrange
        let response = ClassifyResponse { request_id: RequestId::new(request_id), outcome };
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Act
        let round_tripped: ClassifyResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, response);
    }
}
