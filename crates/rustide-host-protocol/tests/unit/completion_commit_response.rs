//! Unit tests for [`CompletionCommitResponse`].

use proptest::{collection, option, prelude::*};

use crate::{CompletionCommitOutcome, CompletionCommitResponse, DocumentChange, RequestId, Utf16Offset};

#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let committed = CompletionCommitOutcome::Committed {
        edits: vec![
            DocumentChange { start: Utf16Offset::new(0), end: Utf16Offset::new(0), text: "using System.Text;\n".to_owned() },
            DocumentChange { start: Utf16Offset::new(40), end: Utf16Offset::new(42), text: "StringBuilder".to_owned() },
        ],
        caret: Some(Utf16Offset::new(72)),
    };
    let cases = [
        (
            "committed with a caret",
            committed,
            concat!(
                r#"{"requestId":9,"outcome":{"kind":"committed","edits":[{"start":0,"end":0,"text":"using System.Text;\n"},"#,
                r#"{"start":40,"end":42,"text":"StringBuilder"}],"caret":72}}"#,
            ),
        ),
        (
            "committed without a caret",
            CompletionCommitOutcome::Committed { edits: Vec::new(), caret: None },
            r#"{"requestId":9,"outcome":{"kind":"committed","edits":[],"caret":null}}"#,
        ),
        ("cancelled", CompletionCommitOutcome::Cancelled, r#"{"requestId":9,"outcome":{"kind":"cancelled"}}"#),
        ("failed", CompletionCommitOutcome::Failed { message: "no change".to_owned() }, r#"{"requestId":9,"outcome":{"kind":"failed","message":"no change"}}"#),
    ];

    for (case, outcome, expected) in cases {
        let response = CompletionCommitResponse { request_id: RequestId::new(9), outcome };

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
        ("in a committed outcome", r#"{"requestId":9,"outcome":{"kind":"committed","edits":[],"caret":null,"extra":1}}"#),
        ("in an edit", r#"{"requestId":9,"outcome":{"kind":"committed","edits":[{"start":0,"end":0,"text":"","extra":1}],"caret":null}}"#),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<CompletionCommitResponse>(json);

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
        ("the edits of a committed outcome", r#"{"requestId":9,"outcome":{"kind":"committed","caret":null}}"#, "edits"),
        ("the message of a failed outcome", r#"{"requestId":9,"outcome":{"kind":"failed"}}"#, "message"),
        ("the end of an edit", r#"{"requestId":9,"outcome":{"kind":"committed","edits":[{"start":0,"text":""}],"caret":null}}"#, "end"),
    ];

    for (case, json, field) in cases {
        // Act
        let result = serde_json::from_str::<CompletionCommitResponse>(json);

        // Assert
        let error = result.expect_err("a response without a required field must be rejected");
        assert!(error.to_string().contains(field), "case: {case}, unexpected error: {error}");
    }
}

#[test]
fn deserialize_when_outcome_kind_is_unknown_should_fail() {
    // Act
    let result = serde_json::from_str::<CompletionCommitResponse>(r#"{"requestId":9,"outcome":{"kind":"guessed"}}"#);

    // Assert
    let error = result.expect_err("an outcome of an unknown kind must be rejected");
    assert!(error.to_string().contains("guessed"), "unexpected error: {error}");
}

/// Returns a strategy for any outcome of a commit request.
fn outcome() -> impl Strategy<Value = CompletionCommitOutcome> {
    prop_oneof![
        (collection::vec((0..=u32::MAX, 0..=u32::MAX, "\\PC{0,24}"), 0..=4), option::of(0..=u32::MAX)).prop_map(|(edits, caret)| {
            CompletionCommitOutcome::Committed {
                edits: edits
                    .into_iter()
                    .map(|(start, end, text)| DocumentChange { start: Utf16Offset::new(start), end: Utf16Offset::new(end), text })
                    .collect(),
                caret: caret.map(Utf16Offset::new),
            }
        }),
        Just(CompletionCommitOutcome::Cancelled),
        "\\PC{0,32}".prop_map(|message| CompletionCommitOutcome::Failed { message }),
    ]
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_response_should_return_the_same_response(request_id in 0..=u64::MAX, outcome in outcome()) {
        // Arrange
        let response = CompletionCommitResponse { request_id: RequestId::new(request_id), outcome };
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Act
        let round_tripped: CompletionCommitResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, response);
    }
}
