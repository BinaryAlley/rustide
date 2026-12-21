//! Unit tests for [`SymbolLocationResponse`].

use proptest::{collection, prelude::*};

use crate::{RequestId, SymbolLocation, SymbolLocationOutcome, SymbolLocationResponse};

/// Covers GODEF-010.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let location = SymbolLocation { path: "C:/Sample/Shelf.cs".to_owned(), start_line: 3, start_column: 14, end_line: 3, end_column: 19 };
    let cases = [
        (
            "completed",
            SymbolLocationOutcome::Completed { locations: vec![location] },
            r#"{"requestId":9,"outcome":{"kind":"completed","locations":[{"path":"C:/Sample/Shelf.cs","startLine":3,"startColumn":14,"endLine":3,"endColumn":19}]}}"#,
        ),
        ("no destination", SymbolLocationOutcome::Completed { locations: Vec::new() }, r#"{"requestId":9,"outcome":{"kind":"completed","locations":[]}}"#),
        ("cancelled", SymbolLocationOutcome::Cancelled, r#"{"requestId":9,"outcome":{"kind":"cancelled"}}"#),
        (
            "failed",
            SymbolLocationOutcome::Failed { message: "no compilation".to_owned() },
            r#"{"requestId":9,"outcome":{"kind":"failed","message":"no compilation"}}"#,
        ),
    ];

    for (case, outcome, expected) in cases {
        let response = SymbolLocationResponse { request_id: RequestId::new(9), outcome };

        // Act
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Assert
        assert_eq!(json, expected, "case: {case}");
    }
}

/// Covers GODEF-010.
#[test]
fn deserialize_when_json_does_not_fit_the_protocol_should_fail() {
    // Arrange
    let cases = [
        ("unknown field in the response", "extra", r#"{"requestId":9,"outcome":{"kind":"cancelled"},"extra":1}"#),
        ("unknown field in a completed outcome", "extra", r#"{"requestId":9,"outcome":{"kind":"completed","locations":[],"extra":1}}"#),
        (
            "unknown field in a location",
            "extra",
            r#"{"requestId":9,"outcome":{"kind":"completed","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"extra":1}]}}"#,
        ),
        ("unknown field in a failed outcome", "extra", r#"{"requestId":9,"outcome":{"kind":"failed","message":"m","extra":1}}"#),
        ("unknown outcome", "partial", r#"{"requestId":9,"outcome":{"kind":"partial"}}"#),
        ("no request", "requestId", r#"{"outcome":{"kind":"cancelled"}}"#),
        ("no outcome", "outcome", r#"{"requestId":9}"#),
        ("no locations", "locations", r#"{"requestId":9,"outcome":{"kind":"completed"}}"#),
        ("no message", "message", r#"{"requestId":9,"outcome":{"kind":"failed"}}"#),
        ("no path", "path", r#"{"requestId":9,"outcome":{"kind":"completed","locations":[{"startLine":1,"startColumn":1,"endLine":1,"endColumn":1}]}}"#),
        (
            "no start line",
            "startLine",
            r#"{"requestId":9,"outcome":{"kind":"completed","locations":[{"path":"a","startColumn":1,"endLine":1,"endColumn":1}]}}"#,
        ),
        (
            "no start column",
            "startColumn",
            r#"{"requestId":9,"outcome":{"kind":"completed","locations":[{"path":"a","startLine":1,"endLine":1,"endColumn":1}]}}"#,
        ),
        ("no end line", "endLine", r#"{"requestId":9,"outcome":{"kind":"completed","locations":[{"path":"a","startLine":1,"startColumn":1,"endColumn":1}]}}"#),
        (
            "no end column",
            "endColumn",
            r#"{"requestId":9,"outcome":{"kind":"completed","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1}]}}"#,
        ),
        (
            "negative start line",
            "-1",
            r#"{"requestId":9,"outcome":{"kind":"completed","locations":[{"path":"a","startLine":-1,"startColumn":1,"endLine":1,"endColumn":1}]}}"#,
        ),
        (
            "line past 32 bits",
            "4294967296",
            r#"{"requestId":9,"outcome":{"kind":"completed","locations":[{"path":"a","startLine":4294967296,"startColumn":1,"endLine":1,"endColumn":1}]}}"#,
        ),
    ];

    for (case, named, json) in cases {
        // Act
        let result = serde_json::from_str::<SymbolLocationResponse>(json);

        // Assert
        let error = result.expect_err("a response that does not fit the protocol must be rejected");
        assert!(error.to_string().contains(named), "case: {case}, unexpected error: {error}");
    }
}

/// Returns a strategy for a destination.
fn location() -> impl Strategy<Value = SymbolLocation> {
    ("\\PC{0,32}", 0..=u32::MAX, 0..=u32::MAX, 0..=u32::MAX, 0..=u32::MAX).prop_map(|(path, start_line, start_column, end_line, end_column)| SymbolLocation {
        path,
        start_line,
        start_column,
        end_line,
        end_column,
    })
}

/// Returns a strategy for any outcome of a request for symbol locations.
fn outcome() -> impl Strategy<Value = SymbolLocationOutcome> {
    prop_oneof![
        collection::vec(location(), 0..4).prop_map(|locations| SymbolLocationOutcome::Completed { locations }),
        Just(SymbolLocationOutcome::Cancelled),
        "\\PC{0,32}".prop_map(|message| SymbolLocationOutcome::Failed { message }),
    ]
}

proptest! {
    /// Covers GODEF-010.
    #[test]
    fn deserialize_when_given_serialized_response_should_return_the_same_response(request_id in 0..=u64::MAX, outcome in outcome()) {
        // Arrange
        let response = SymbolLocationResponse { request_id: RequestId::new(request_id), outcome };
        let json = serde_json::to_string(&response).expect("a response always serializes");

        // Act
        let round_tripped: SymbolLocationResponse = serde_json::from_str(&json).expect("serialized output always deserializes");

        // Assert
        prop_assert_eq!(round_tripped, response);
    }
}
