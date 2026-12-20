//! Unit tests for [`HighlightSymbolResponse`].

use proptest::{collection, prelude::*};

use crate::{HighlightKind, HighlightSymbolOutcome, HighlightSymbolResponse, HighlightedRange, RequestId, Utf16Offset};

/// Covers SYMHIGH-030.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let cases = [
        (
            "completed",
            HighlightSymbolOutcome::Completed {
                highlights: vec![
                    HighlightedRange { start: Utf16Offset::new(6), end: Utf16Offset::new(11), kind: HighlightKind::Definition },
                    HighlightedRange { start: Utf16Offset::new(25), end: Utf16Offset::new(30), kind: HighlightKind::Reference },
                ],
            },
            r#"{"requestId":9,"outcome":{"kind":"completed","highlights":[{"start":6,"end":11,"kind":"definition"},{"start":25,"end":30,"kind":"reference"}]}}"#,
        ),
        (
            "completed where there is no symbol",
            HighlightSymbolOutcome::Completed { highlights: Vec::new() },
            r#"{"requestId":9,"outcome":{"kind":"completed","highlights":[]}}"#,
        ),
        ("cancelled", HighlightSymbolOutcome::Cancelled, r#"{"requestId":9,"outcome":{"kind":"cancelled"}}"#),
        (
            "failed",
            HighlightSymbolOutcome::Failed { message: "no compilation".to_owned() },
            r#"{"requestId":9,"outcome":{"kind":"failed","message":"no compilation"}}"#,
        ),
    ];

    for (case, outcome, expected) in cases {
        let response = HighlightSymbolResponse { request_id: RequestId::new(9), outcome };

        // Act
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Assert
        assert_eq!(json, expected, "case: {case}");
    }
}

/// Covers SYMHIGH-030.
#[test]
fn deserialize_when_json_does_not_fit_the_protocol_should_fail() {
    // Arrange: each case with a part of the message that names what is wrong.
    let cases = [
        ("unknown field in the response", "extra", r#"{"requestId":9,"outcome":{"kind":"cancelled"},"extra":1}"#),
        ("unknown field in a completed outcome", "extra", r#"{"requestId":9,"outcome":{"kind":"completed","highlights":[],"extra":1}}"#),
        ("unknown field in a failed outcome", "extra", r#"{"requestId":9,"outcome":{"kind":"failed","message":"m","extra":1}}"#),
        (
            "unknown field in a highlight",
            "extra",
            r#"{"requestId":9,"outcome":{"kind":"completed","highlights":[{"start":6,"end":11,"kind":"definition","extra":1}]}}"#,
        ),
        ("unknown outcome", "partial", r#"{"requestId":9,"outcome":{"kind":"partial"}}"#),
        ("unknown kind of highlight", "write", r#"{"requestId":9,"outcome":{"kind":"completed","highlights":[{"start":6,"end":11,"kind":"write"}]}}"#),
        (
            "highlight kind in another letter case",
            "Definition",
            r#"{"requestId":9,"outcome":{"kind":"completed","highlights":[{"start":6,"end":11,"kind":"Definition"}]}}"#,
        ),
        ("no request", "requestId", r#"{"outcome":{"kind":"cancelled"}}"#),
        ("no outcome", "outcome", r#"{"requestId":9}"#),
        ("no highlights", "highlights", r#"{"requestId":9,"outcome":{"kind":"completed"}}"#),
        ("no message", "message", r#"{"requestId":9,"outcome":{"kind":"failed"}}"#),
        ("no start", "start", r#"{"requestId":9,"outcome":{"kind":"completed","highlights":[{"end":11,"kind":"definition"}]}}"#),
        ("no end", "end", r#"{"requestId":9,"outcome":{"kind":"completed","highlights":[{"start":6,"kind":"definition"}]}}"#),
        ("no kind of highlight", "kind", r#"{"requestId":9,"outcome":{"kind":"completed","highlights":[{"start":6,"end":11}]}}"#),
        ("negative start", "-1", r#"{"requestId":9,"outcome":{"kind":"completed","highlights":[{"start":-1,"end":11,"kind":"definition"}]}}"#),
        ("end too large", "4294967296", r#"{"requestId":9,"outcome":{"kind":"completed","highlights":[{"start":6,"end":4294967296,"kind":"definition"}]}}"#),
    ];

    for (case, named, json) in cases {
        // Act
        let result = serde_json::from_str::<HighlightSymbolResponse>(json);

        // Assert
        let error = result.expect_err("a response that does not fit the protocol must be rejected");
        assert!(error.to_string().contains(named), "case: {case}, unexpected error: {error}");
    }
}

/// Returns a strategy for any outcome of a request to highlight a symbol.
fn outcome() -> impl Strategy<Value = HighlightSymbolOutcome> {
    let highlight = (0..=u32::MAX, 0..=u32::MAX, prop_oneof![Just(HighlightKind::Definition), Just(HighlightKind::Reference)])
        .prop_map(|(start, end, kind)| HighlightedRange { start: Utf16Offset::new(start), end: Utf16Offset::new(end), kind });
    prop_oneof![
        collection::vec(highlight, 0..4).prop_map(|highlights| HighlightSymbolOutcome::Completed { highlights }),
        Just(HighlightSymbolOutcome::Cancelled),
        "\\PC{0,32}".prop_map(|message| HighlightSymbolOutcome::Failed { message }),
    ]
}

proptest! {
    /// Covers SYMHIGH-030.
    #[test]
    fn deserialize_when_given_serialized_response_should_return_the_same_response(request_id in 0..=u64::MAX, outcome in outcome()) {
        // Arrange
        let response = HighlightSymbolResponse { request_id: RequestId::new(request_id), outcome };
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Act
        let round_tripped: HighlightSymbolResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, response);
    }
}
