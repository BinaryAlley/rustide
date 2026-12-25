//! Unit tests for [`UnnecessaryCodeResponse`].

use proptest::{collection, prelude::*, sample::select};

use crate::{RequestId, UnnecessaryCodeKind, UnnecessaryCodeOutcome, UnnecessaryCodeResponse, UnnecessaryRange, Utf16Offset};

/// Every kind of unnecessary code, with its name on the wire.
const KINDS: [(UnnecessaryCodeKind, &str); 4] = [
    (UnnecessaryCodeKind::UnusedUsing, "unusedUsing"),
    (UnnecessaryCodeKind::RedundantCast, "redundantCast"),
    (UnnecessaryCodeKind::UnneededThis, "unneededThis"),
    (UnnecessaryCodeKind::UnreachableStatement, "unreachableStatement"),
];

/// Covers SYNTAX-092.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let completed = UnnecessaryCodeOutcome::Completed {
        ranges: vec![
            UnnecessaryRange { start: Utf16Offset::new(0), length: 13, kind: UnnecessaryCodeKind::UnusedUsing },
            UnnecessaryRange { start: Utf16Offset::new(40), length: 5, kind: UnnecessaryCodeKind::RedundantCast },
        ],
    };
    let cases = [
        (
            "completed",
            completed,
            r#"{"requestId":9,"outcome":{"kind":"completed","ranges":[{"start":0,"length":13,"kind":"unusedUsing"},{"start":40,"length":5,"kind":"redundantCast"}]}}"#,
        ),
        ("completed without pieces", UnnecessaryCodeOutcome::Completed { ranges: Vec::new() }, r#"{"requestId":9,"outcome":{"kind":"completed","ranges":[]}}"#),
        ("cancelled", UnnecessaryCodeOutcome::Cancelled, r#"{"requestId":9,"outcome":{"kind":"cancelled"}}"#),
        (
            "failed",
            UnnecessaryCodeOutcome::Failed { message: "no analysis".to_owned() },
            r#"{"requestId":9,"outcome":{"kind":"failed","message":"no analysis"}}"#,
        ),
    ];

    for (case, outcome, expected) in cases {
        let response = UnnecessaryCodeResponse { request_id: RequestId::new(9), outcome };

        // Act
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Assert
        assert_eq!(json, expected, "case: {case}");
    }
}

/// Covers SYNTAX-092.
#[test]
fn serialize_when_given_each_kind_should_write_its_name() {
    for (kind, name) in KINDS {
        // Act
        let json = serde_json::to_string(&kind).expect("a kind always serializes");

        // Assert
        assert_eq!(json, format!(r#""{name}""#));
        assert_eq!(serde_json::from_str::<UnnecessaryCodeKind>(&json).expect("serialized output always deserializes"), kind);
    }
}

/// Covers SYNTAX-092.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let cases = [
        ("in the response", r#"{"requestId":9,"outcome":{"kind":"cancelled"},"extra":1}"#),
        ("in the outcome", r#"{"requestId":9,"outcome":{"kind":"failed","message":"m","extra":1}}"#),
        ("in a piece", r#"{"requestId":9,"outcome":{"kind":"completed","ranges":[{"start":0,"length":1,"kind":"unusedUsing","extra":1}]}}"#),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<UnnecessaryCodeResponse>(json);

        // Assert
        let error = result.expect_err("a response with an unknown field must be rejected");
        assert!(error.to_string().contains("extra"), "case: {case}, unexpected error: {error}");
    }
}

/// Covers SYNTAX-092.
#[test]
fn deserialize_when_json_misses_a_field_should_fail() {
    // Arrange
    let cases = [
        ("the outcome", r#"{"requestId":9}"#, "outcome"),
        ("the pieces of a completed outcome", r#"{"requestId":9,"outcome":{"kind":"completed"}}"#, "ranges"),
        ("the message of a failed outcome", r#"{"requestId":9,"outcome":{"kind":"failed"}}"#, "message"),
        ("the length of a piece", r#"{"requestId":9,"outcome":{"kind":"completed","ranges":[{"start":0,"kind":"unusedUsing"}]}}"#, "length"),
        ("the kind of a piece", r#"{"requestId":9,"outcome":{"kind":"completed","ranges":[{"start":0,"length":1}]}}"#, "kind"),
    ];

    for (case, json, field) in cases {
        // Act
        let result = serde_json::from_str::<UnnecessaryCodeResponse>(json);

        // Assert
        let error = result.expect_err("a response without a required field must be rejected");
        assert!(error.to_string().contains(field), "case: {case}, unexpected error: {error}");
    }
}

/// Covers SYNTAX-092.
#[test]
fn deserialize_when_a_kind_is_unknown_should_fail() {
    // Arrange
    let cases = [
        ("of the outcome", r#"{"requestId":9,"outcome":{"kind":"guessed"}}"#),
        ("of a piece", r#"{"requestId":9,"outcome":{"kind":"completed","ranges":[{"start":0,"length":1,"kind":"guessed"}]}}"#),
    ];

    for (case, json) in cases {
        // Act
        let result = serde_json::from_str::<UnnecessaryCodeResponse>(json);

        // Assert
        let error = result.expect_err("an unknown kind must be rejected");
        assert!(error.to_string().contains("guessed"), "case: {case}, unexpected error: {error}");
    }
}

/// Returns a strategy for any outcome of a request for unnecessary code.
fn outcome() -> impl Strategy<Value = UnnecessaryCodeOutcome> {
    prop_oneof![
        collection::vec((0..=u32::MAX, 0..=u32::MAX, select(&KINDS)), 0..=4).prop_map(|ranges| UnnecessaryCodeOutcome::Completed {
            ranges: ranges.into_iter().map(|(start, length, (kind, _))| UnnecessaryRange { start: Utf16Offset::new(start), length, kind }).collect(),
        }),
        Just(UnnecessaryCodeOutcome::Cancelled),
        "\\PC{0,32}".prop_map(|message| UnnecessaryCodeOutcome::Failed { message }),
    ]
}

proptest! {
    #[test]
    fn deserialize_when_given_serialized_response_should_return_the_same_response(request_id in 0..=u64::MAX, outcome in outcome()) {
        // Arrange
        let response = UnnecessaryCodeResponse { request_id: RequestId::new(request_id), outcome };
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Act
        let round_tripped: UnnecessaryCodeResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, response);
    }
}
