//! Unit tests for [`SymbolLocationResponse`].

use proptest::{collection, option, prelude::*};

use crate::{DescriptionPart, RequestId, SymbolLocation, SymbolLocationOutcome, SymbolLocationResponse};

/// Covers GODEF-010 and GODEF-015.
#[test]
fn serialize_when_called_should_produce_the_wire_format() {
    // Arrange
    let location = SymbolLocation {
        path: "C:/Sample/Shelf.cs".to_owned(),
        start_line: 3,
        start_column: 14,
        end_line: 3,
        end_column: 19,
        code: vec![
            DescriptionPart { text: "class".to_owned(), classification: Some("keyword".to_owned()) },
            DescriptionPart { text: " ".to_owned(), classification: None },
            DescriptionPart { text: "Shelf".to_owned(), classification: Some("type.class".to_owned()) },
        ],
    };
    let location_without_code =
        SymbolLocation { path: "C:/Sample/Shelf.cs".to_owned(), start_line: 3, start_column: 14, end_line: 3, end_column: 19, code: Vec::new() };
    let cases = [
        (
            "completed",
            SymbolLocationOutcome::Completed { symbol: "ValueObject".to_owned(), locations: vec![location] },
            concat!(
                r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"C:/Sample/Shelf.cs","startLine":3,"startColumn":14,"endLine":3,"endColumn":19,"#,
                r#""code":[{"text":"class","classification":"keyword"},{"text":" ","classification":null},{"text":"Shelf","classification":"type.class"}]}]}}"#,
            ),
        ),
        (
            "a location whose code has no parts",
            SymbolLocationOutcome::Completed { symbol: "ValueObject".to_owned(), locations: vec![location_without_code] },
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"C:/Sample/Shelf.cs","startLine":3,"startColumn":14,"endLine":3,"endColumn":19,"code":[]}]}}"#,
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

/// Covers GODEF-015.
#[test]
fn serialize_when_a_location_has_a_code_should_write_the_code_after_the_range_and_each_part_as_text_then_classification() {
    // Arrange
    let location = SymbolLocation {
        path: "a".to_owned(),
        start_line: 1,
        start_column: 2,
        end_line: 3,
        end_column: 4,
        code: vec![DescriptionPart { text: "b".to_owned(), classification: Some("c".to_owned()) }],
    };
    let response = SymbolLocationResponse {
        request_id: RequestId::new(9),
        outcome: SymbolLocationOutcome::Completed { symbol: "d".to_owned(), locations: vec![location] },
    };
    let fields_in_order =
        [r#""path":"#, r#""startLine":"#, r#""startColumn":"#, r#""endLine":"#, r#""endColumn":"#, r#""code":"#, r#""text":"#, r#""classification":"#];

    // Act
    let json = serde_json::to_string(&response).expect("a response always serializes");

    // Assert
    let positions: Vec<Option<usize>> = fields_in_order.iter().map(|field| json.find(field)).collect();
    assert!(positions.iter().all(Option::is_some), "a field is missing: {json}");
    assert!(positions.is_sorted(), "the fields are in another order: {json}");
}

/// Covers GODEF-015.
#[test]
fn deserialize_when_json_is_the_wire_format_should_return_the_response() {
    // Arrange
    let location_with = |code: Vec<DescriptionPart>| SymbolLocationResponse {
        request_id: RequestId::new(9),
        outcome: SymbolLocationOutcome::Completed {
            symbol: "ValueObject".to_owned(),
            locations: vec![SymbolLocation { path: "C:/Sample/Shelf.cs".to_owned(), start_line: 3, start_column: 14, end_line: 3, end_column: 19, code }],
        },
    };
    let cases = [
        (
            "the example of GODEF-015",
            concat!(
                r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"C:/Sample/Shelf.cs","startLine":3,"startColumn":14,"endLine":3,"endColumn":19,"#,
                r#""code":[{"text":"class","classification":"keyword"},{"text":" ","classification":null},{"text":"Shelf","classification":"type.class"}]}]}}"#,
            ),
            location_with(vec![
                DescriptionPart { text: "class".to_owned(), classification: Some("keyword".to_owned()) },
                DescriptionPart { text: " ".to_owned(), classification: None },
                DescriptionPart { text: "Shelf".to_owned(), classification: Some("type.class".to_owned()) },
            ]),
        ),
        (
            "a code without parts",
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"C:/Sample/Shelf.cs","startLine":3,"startColumn":14,"endLine":3,"endColumn":19,"code":[]}]}}"#,
            location_with(Vec::new()),
        ),
        (
            "one part without a color of its own",
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"C:/Sample/Shelf.cs","startLine":3,"startColumn":14,"endLine":3,"endColumn":19,"code":[{"text":"é𝄞 { }","classification":null}]}]}}"#,
            location_with(vec![DescriptionPart { text: "é𝄞 { }".to_owned(), classification: None }]),
        ),
    ];

    for (case, json, expected) in cases {
        // Act
        let result = serde_json::from_str::<SymbolLocationResponse>(json);

        // Assert
        assert_eq!(result.map_err(|error| error.to_string()), Ok(expected), "case: {case}");
    }
}

/// Covers GODEF-010 and GODEF-015.
#[test]
fn deserialize_when_json_has_an_unknown_field_should_fail() {
    // Arrange
    let cases = [
        ("unknown field in the response", "extra", r#"{"requestId":9,"outcome":{"kind":"cancelled"},"extra":1}"#),
        ("unknown field in a completed outcome", "extra", r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[],"extra":1}}"#),
        (
            "unknown field in a location",
            "extra",
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[],"extra":1}]}}"#,
        ),
        (
            "unknown field in a part of a code",
            "extra",
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[{"text":"class","classification":"keyword","extra":1}]}]}}"#,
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

/// Covers GODEF-010 and GODEF-015.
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
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[]}]}}"#,
        ),
        (
            "no start line",
            "startLine",
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startColumn":1,"endLine":1,"endColumn":1,"code":[]}]}}"#,
        ),
        (
            "no start column",
            "startColumn",
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"endLine":1,"endColumn":1,"code":[]}]}}"#,
        ),
        (
            "no end line",
            "endLine",
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endColumn":1,"code":[]}]}}"#,
        ),
        (
            "no end column",
            "endColumn",
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"code":[]}]}}"#,
        ),
        (
            "no code",
            "code",
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1}]}}"#,
        ),
        (
            "no text in a part of a code",
            "text",
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[{"classification":"keyword"}]}]}}"#,
        ),
        (
            "no classification in a part of a code",
            "classification",
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[{"text":"class"}]}]}}"#,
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

/// Covers GODEF-015: each case names the value that the error reports as being of the wrong kind.
#[test]
fn deserialize_when_code_is_not_a_list_of_parts_should_fail() {
    // Arrange
    let response_with_code = |code: &str| {
        format!(
            r#"{{"requestId":9,"outcome":{{"kind":"completed","symbol":"ValueObject","locations":[{{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":{code}}}]}}}}"#
        )
    };
    let cases = [
        ("code that is a string, as in version 13", r#"string "class Shelf""#, response_with_code(r#""class Shelf""#)),
        ("code that is null", "null", response_with_code("null")),
        ("code that is one part outside a list", "map", response_with_code(r#"{"text":"class","classification":"keyword"}"#)),
        ("part that is a string", r#"string "class""#, response_with_code(r#"["class"]"#)),
        ("part that is a number", "integer `7`", response_with_code("[7]")),
        ("part that is null", "null", response_with_code("[null]")),
        ("text that is a number", "integer `1`", response_with_code(r#"[{"text":1,"classification":"keyword"}]"#)),
        ("text that is a boolean", "boolean `true`", response_with_code(r#"[{"text":true,"classification":"keyword"}]"#)),
        ("text that is null", "null", response_with_code(r#"[{"text":null,"classification":"keyword"}]"#)),
        ("classification that is a number", "integer `7`", response_with_code(r#"[{"text":"class","classification":7}]"#)),
        ("classification that is a boolean", "boolean `false`", response_with_code(r#"[{"text":"class","classification":false}]"#)),
        ("classification that is an object", "map", response_with_code(r#"[{"text":"class","classification":{"name":"keyword"}}]"#)),
        (
            "wrong part after a well-formed one",
            "integer `2`",
            response_with_code(r#"[{"text":"class","classification":"keyword"},{"text":2,"classification":null}]"#),
        ),
    ];

    for (case, named, json) in cases {
        // Act
        let result = serde_json::from_str::<SymbolLocationResponse>(&json);

        // Assert
        let error = result.expect_err("a response whose code is not a list of parts must be rejected");
        let message = error.to_string();
        assert!(message.contains("invalid type") && message.contains(named), "case: {case}, unexpected error: {error}");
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
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":-1,"startColumn":1,"endLine":1,"endColumn":1,"code":[]}]}}"#,
        ),
        (
            "line past 32 bits",
            "4294967296",
            r#"{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":4294967296,"startColumn":1,"endLine":1,"endColumn":1,"code":[]}]}}"#,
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

/// Returns a strategy for the parts of a destination's code, with and without a classification.
fn code() -> impl Strategy<Value = Vec<DescriptionPart>> {
    collection::vec(("\\PC{0,24}", option::of("[a-z.-]{1,24}")), 0..=4)
        .prop_map(|parts| parts.into_iter().map(|(text, classification)| DescriptionPart { text, classification }).collect())
}

/// Returns a strategy for a destination.
fn location() -> impl Strategy<Value = SymbolLocation> {
    ("\\PC{0,32}", 0..=u32::MAX, 0..=u32::MAX, 0..=u32::MAX, 0..=u32::MAX, code())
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
    /// Covers GODEF-010 and GODEF-015.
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
