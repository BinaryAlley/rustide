//! Unit tests for [`FormatResponse`].

use proptest::{collection, prelude::*};

use crate::{DocumentChange, FormatOutcome, FormatResponse, RequestId, Utf16Offset};

/// Covers FORMAT-020.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let edits = vec![
        DocumentChange { start: Utf16Offset::new(3), end: Utf16Offset::new(5), text: "\n    ".to_owned() },
        DocumentChange { start: Utf16Offset::new(9), end: Utf16Offset::new(10), text: String::new() },
    ];
    let cases = [
        (
            "formatted",
            FormatOutcome::Formatted { edits },
            r#"{"requestId":9,"outcome":{"kind":"formatted","edits":[{"start":3,"end":5,"text":"\n    "},{"start":9,"end":10,"text":""}]}}"#,
        ),
        ("nothing to change", FormatOutcome::Formatted { edits: Vec::new() }, r#"{"requestId":9,"outcome":{"kind":"formatted","edits":[]}}"#),
        ("cancelled", FormatOutcome::Cancelled, r#"{"requestId":9,"outcome":{"kind":"cancelled"}}"#),
        ("failed", FormatOutcome::Failed { message: "no formatting".to_owned() }, r#"{"requestId":9,"outcome":{"kind":"failed","message":"no formatting"}}"#),
    ];

    for (case, outcome, expected) in cases {
        let response = FormatResponse { request_id: RequestId::new(9), outcome };

        // Act
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Assert
        assert_eq!(json, expected, "case: {case}");
    }
}

/// Covers FORMAT-020.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let cases = [
        ("in the response", r#"{"requestId":9,"outcome":{"kind":"failed","message":"m"},"extra":1}"#),
        ("in a failed outcome", r#"{"requestId":9,"outcome":{"kind":"failed","message":"m","extra":1}}"#),
        ("in a formatted outcome", r#"{"requestId":9,"outcome":{"kind":"formatted","edits":[],"extra":1}}"#),
        ("in an edit", r#"{"requestId":9,"outcome":{"kind":"formatted","edits":[{"start":0,"end":0,"text":"","extra":1}]}}"#),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<FormatResponse>(json);

        // Assert
        let error = result.expect_err("a response with an unknown field must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}

/// Returns a strategy for any outcome of a request to format.
fn outcome() -> impl Strategy<Value = FormatOutcome> {
    let edit = (0..=u32::MAX, 0..=u32::MAX, "[ \t\r\n]{0,24}").prop_map(|(start, end, text)| DocumentChange {
        start: Utf16Offset::new(start),
        end: Utf16Offset::new(end),
        text,
    });
    prop_oneof![
        collection::vec(edit, 0..=4).prop_map(|edits| FormatOutcome::Formatted { edits }),
        Just(FormatOutcome::Cancelled),
        "\\PC{0,32}".prop_map(|message| FormatOutcome::Failed { message }),
    ]
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_response_should_return_the_same_response(request_id in 0..=u64::MAX, outcome in outcome()) {
        // Arrange
        let response = FormatResponse { request_id: RequestId::new(request_id), outcome };
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Act
        let round_tripped: FormatResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, response);
    }
}
