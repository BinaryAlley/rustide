//! Unit tests for [`SymbolLocationResponse`].

use proptest::{collection, prelude::*};

use crate::{RequestId, SymbolLocation, SymbolLocationOutcome, SymbolLocationResponse};

/// Covers GODEF-010.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let location =
        SymbolLocation { path: "C:/Sample/Shelf.cs".to_owned(), start_line: 3, start_column: 14, end_line: 3, end_column: 19, code: "class Shelf".to_owned() };
    let cases = [
        (
            "completed",
            SymbolLocationOutcome::Completed { symbol: "ValueObject".to_owned(), locations: vec![location] },
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"C:/Sample/Shelf.cs","startLine":3,"startColumn":14,"endLine":3,"endColumn":19,"code":"class Shelf"}]}}"#,
        ),
        (
            "no destination",
            SymbolLocationOutcome::Completed { symbol: String::new(), locations: Vec::new() },
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"","locations":[]}}"#,
        ),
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
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let cases = [
        ("unknown field in the response", "extra", r#"{"requestId":9,"outcome":{"kind":"cancelled"},"extra":1}"#),
        ("unknown field in a completed outcome", "extra", r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[],"extra":1}}"#),
        (
            "unknown field in a location",
            "extra",
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":"class Shelf","extra":1}]}}"#,
        ),
        ("unknown field in a failed outcome", "extra", r#"{"requestId":9,"outcome":{"kind":"failed","message":"m","extra":1}}"#),
        ("unknown outcome", "partial", r#"{"requestId":9,"outcome":{"kind":"partial"}}"#),
    ];

    for (case, named, json) in cases {
        // Act
        let result = serde_json::from_str::<SymbolLocationResponse>(json);

        // Assert
        let error = result.expect_err("a response with an unknown field or outcome must be rejected");
        assert!(error.to_string().contains(named), "case: {case}, unexpected error: {error}");
    }
}

/// Covers GODEF-010.
#[test]
fn deserialize_when_json_is_missing_a_field_should_fail() {
    // Arrange
    let cases = [
        ("no request", "requestId", r#"{"outcome":{"kind":"cancelled"}}"#),
        ("no outcome", "outcome", r#"{"requestId":9}"#),
        ("no symbol", "symbol", r#"{"requestId":9,"outcome":{"kind":"completed","locations":[]}}"#),
        ("no locations", "locations", r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject"}}"#),
        ("no message", "message", r#"{"requestId":9,"outcome":{"kind":"failed"}}"#),
        (
            "no path",
            "path",
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":"class Shelf"}]}}"#,
        ),
        (
            "no start line",
            "startLine",
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startColumn":1,"endLine":1,"endColumn":1,"code":"class Shelf"}]}}"#,
        ),
        (
            "no start column",
            "startColumn",
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"endLine":1,"endColumn":1,"code":"class Shelf"}]}}"#,
        ),
        (
            "no end line",
            "endLine",
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endColumn":1,"code":"class Shelf"}]}}"#,
        ),
        (
            "no end column",
            "endColumn",
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"code":"class Shelf"}]}}"#,
        ),
        (
            "no code",
            "code",
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1}]}}"#,
        ),
    ];

    for (case, named, json) in cases {
        // Act
        let result = serde_json::from_str::<SymbolLocationResponse>(json);

        // Assert
        let error = result.expect_err("a response with a missing field must be rejected");
        assert!(error.to_string().contains(named), "case: {case}, unexpected error: {error}");
    }
}

/// Covers GODEF-010.
#[test]
fn deserialize_when_json_has_a_wrong_type_or_out_of_range_value_should_fail() {
    // Arrange
    let cases = [
        ("symbol that is a number", "invalid type", r#"{"requestId":9,"outcome":{"kind":"completed","symbol":1,"locations":[]}}"#),
        (
            "code that is a number",
            "invalid type",
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":1}]}}"#,
        ),
        ("locations that are not a list", "invalid type", r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":{}}}"#),
        (
            "negative start line",
            "-1",
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":-1,"startColumn":1,"endLine":1,"endColumn":1,"code":"class Shelf"}]}}"#,
        ),
        (
            "line past 32 bits",
            "4294967296",
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":4294967296,"startColumn":1,"endLine":1,"endColumn":1,"code":"class Shelf"}]}}"#,
        ),
    ];

    for (case, named, json) in cases {
        // Act
        let result = serde_json::from_str::<SymbolLocationResponse>(json);

        // Assert
        let error = result.expect_err("a response with a wrong type or out-of-range value must be rejected");
        assert!(error.to_string().contains(named), "case: {case}, unexpected error: {error}");
    }
}

/// Returns a strategy for a destination.
fn location() -> impl Strategy<Value = SymbolLocation> {
    ("\\PC{0,32}", 0..=u32::MAX, 0..=u32::MAX, 0..=u32::MAX, 0..=u32::MAX, "\\PC{0,32}")
        .prop_map(|(path, start_line, start_column, end_line, end_column, code)| SymbolLocation { path, start_line, start_column, end_line, end_column, code })
}

/// Returns a strategy for any outcome of a request for symbol locations.
fn outcome() -> impl Strategy<Value = SymbolLocationOutcome> {
    prop_oneof![
        ("\\PC{0,32}", collection::vec(location(), 0..4)).prop_map(|(symbol, locations)| SymbolLocationOutcome::Completed { symbol, locations }),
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
