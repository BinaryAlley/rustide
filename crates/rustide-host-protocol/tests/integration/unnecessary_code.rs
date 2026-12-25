//! Tests for the messages about unnecessary code and for the coloring settings of a request for colors (SYNTAX-092 in specs/editor/syntax-coloring.md), as
//! lines of JSON: what is written on the wire is the contract with the language host, whatever the types on either side are called.

use rustide_host_protocol::{MessageToHost, ProtocolError, decode_message_from_host};
use serde_json::Value;

/// A well-formed answer with one piece.
const UNNECESSARY_CODE_LINE: &str =
    r#"{"type":"unnecessaryCodeResponse","body":{"requestId":7,"outcome":{"kind":"completed","ranges":[{"start":3,"length":13,"kind":"unusedUsing"}]}}}"#;

/// A well-formed answer of a language host that could not analyze the document.
const FAILED_LINE: &str = r#"{"type":"unnecessaryCodeResponse","body":{"requestId":7,"outcome":{"kind":"failed","message":"no analysis"}}}"#;

/// A well-formed request for the unnecessary code of a document.
const UNNECESSARY_CODE_REQUEST: &str = r#"{"type":"unnecessaryCodeRequest","body":{"requestId":7,"path":"C:/Sample/Shelf.cs","version":4}}"#;

/// A well-formed request for the colors of a document, without regular expressions and with JSON.
const CLASSIFY_REQUEST: &str = concat!(
    r#"{"type":"classifyRequest","body":{"requestId":7,"path":"C:/Sample/Shelf.cs","version":4,"start":10,"end":152,"#,
    r#""colorizeRegularExpressions":false,"colorizeJson":true}}"#,
);

/// Covers SYNTAX-092: every kind of piece and every ending is read, and written again with the same fields and values.
#[test]
fn decode_message_from_host_when_line_is_an_unnecessary_code_response_should_keep_every_value() {
    // Arrange
    let cases = [
        ("an unused using", UNNECESSARY_CODE_LINE.to_owned()),
        ("a redundant cast", UNNECESSARY_CODE_LINE.replace("unusedUsing", "redundantCast")),
        ("an unneeded this", UNNECESSARY_CODE_LINE.replace("unusedUsing", "unneededThis")),
        ("an unreachable statement", UNNECESSARY_CODE_LINE.replace("unusedUsing", "unreachableStatement")),
        ("the largest values", UNNECESSARY_CODE_LINE.replace(r#""start":3,"length":13"#, r#""start":4294967295,"length":4294967295"#)),
        (
            "a cast inside a statement",
            UNNECESSARY_CODE_LINE.replace(
                r#"{"start":3,"length":13,"kind":"unusedUsing"}"#,
                r#"{"start":3,"length":13,"kind":"unreachableStatement"},{"start":3,"length":5,"kind":"redundantCast"}"#,
            ),
        ),
        ("no pieces", UNNECESSARY_CODE_LINE.replace(r#"{"start":3,"length":13,"kind":"unusedUsing"}"#, "")),
        ("cancelled", r#"{"type":"unnecessaryCodeResponse","body":{"requestId":18446744073709551615,"outcome":{"kind":"cancelled"}}}"#.to_owned()),
        ("failed", FAILED_LINE.replace("no analysis", r"é𝄞\u0000")),
    ];

    for (case, line) in cases {
        // Act
        let decoded = decode_message_from_host(&line);

        // Assert
        let written = decoded.map_err(|error| error.to_string()).and_then(|message| serde_json::to_value(&message).map_err(|error| error.to_string()));
        let sent: Value = serde_json::from_str(&line).expect("the line is JSON");
        assert_eq!(written, Ok(sent), "case: {case}");
    }
}

/// Covers SYNTAX-092: an answer that is not a message of this version is refused whole. Each case is a well-formed line with one thing changed, so that nothing
/// but the change can be what is refused.
#[test]
fn decode_message_from_host_when_an_unnecessary_code_response_is_malformed_should_return_invalid_message() {
    // Arrange
    let deep_nesting = format!(r#""ranges":[{}{},{{"#, "[".repeat(1_000), "]".repeat(1_000));
    let long_number = format!(r#""start":{}"#, "7".repeat(1_048_576));
    let two_messages = format!("}}}}{UNNECESSARY_CODE_LINE}");
    let cases = [
        ("a kind the protocol does not define", UNNECESSARY_CODE_LINE, r#""kind":"unusedUsing""#, r#""kind":"unusedMember""#),
        ("a kind in other letters", UNNECESSARY_CODE_LINE, r#""kind":"unusedUsing""#, r#""kind":"UnusedUsing""#),
        ("a kind that is a number", UNNECESSARY_CODE_LINE, r#""kind":"unusedUsing""#, r#""kind":0"#),
        ("a kind that is null", UNNECESSARY_CODE_LINE, r#""kind":"unusedUsing""#, r#""kind":null"#),
        ("a piece without its kind", UNNECESSARY_CODE_LINE, r#","kind":"unusedUsing""#, ""),
        ("a piece without its start", UNNECESSARY_CODE_LINE, r#""start":3,"#, ""),
        ("a piece without its length", UNNECESSARY_CODE_LINE, r#""length":13,"#, ""),
        ("a piece with an end", UNNECESSARY_CODE_LINE, r#""length":13"#, r#""length":13,"end":16"#),
        ("a piece with its start twice", UNNECESSARY_CODE_LINE, r#""start":3"#, r#""start":3,"start":4"#),
        ("a negative start", UNNECESSARY_CODE_LINE, r#""start":3"#, r#""start":-3"#),
        ("a start past 32 bits", UNNECESSARY_CODE_LINE, r#""start":3"#, r#""start":4294967296"#),
        ("a start of a megabyte of digits", UNNECESSARY_CODE_LINE, r#""start":3"#, &long_number),
        ("a start that is text", UNNECESSARY_CODE_LINE, r#""start":3"#, r#""start":"3""#),
        ("a negative length", UNNECESSARY_CODE_LINE, r#""length":13"#, r#""length":-13"#),
        ("a length past 32 bits", UNNECESSARY_CODE_LINE, r#""length":13"#, r#""length":4294967296"#),
        ("a length that is not whole", UNNECESSARY_CODE_LINE, r#""length":13"#, r#""length":13.5"#),
        ("a piece that is null", UNNECESSARY_CODE_LINE, r#""ranges":[{"#, r#""ranges":[null,{"#),
        ("pieces nested 1,000 levels deep", UNNECESSARY_CODE_LINE, r#""ranges":[{"#, &deep_nesting),
        ("pieces that are a count", UNNECESSARY_CODE_LINE, r#"[{"start":3,"length":13,"kind":"unusedUsing"}]"#, "1"),
        ("an outcome without its pieces", UNNECESSARY_CODE_LINE, r#","ranges":[{"start":3,"length":13,"kind":"unusedUsing"}]"#, ""),
        ("the outcome of colors", UNNECESSARY_CODE_LINE, r#""kind":"completed""#, r#""kind":"classified""#),
        ("a completed outcome with a message", UNNECESSARY_CODE_LINE, r#""kind":"completed""#, r#""kind":"completed","message":"m""#),
        ("no request", UNNECESSARY_CODE_LINE, r#""requestId":7,"#, ""),
        ("a negative request", UNNECESSARY_CODE_LINE, r#""requestId":7"#, r#""requestId":-7"#),
        ("a request past 64 bits", UNNECESSARY_CODE_LINE, r#""requestId":7"#, r#""requestId":18446744073709551616"#),
        ("a field the protocol does not define", UNNECESSARY_CODE_LINE, r#""requestId":7"#, r#""requestId":7,"version":4"#),
        ("a type in other letters", UNNECESSARY_CODE_LINE, "unnecessaryCodeResponse", "UnnecessaryCodeResponse"),
        ("a truncated line", UNNECESSARY_CODE_LINE, r#","length":13,"kind":"unusedUsing"}]}}}"#, r#","len"#),
        ("two messages on one line", UNNECESSARY_CODE_LINE, "}}", &two_messages),
        ("a failure without its message", FAILED_LINE, r#","message":"no analysis""#, ""),
        ("a failure whose message is half a character", FAILED_LINE, "no analysis", r"\uD834"),
        ("a failure with pieces", FAILED_LINE, r#""kind":"failed""#, r#""kind":"failed","ranges":[]"#),
    ];

    for (case, well_formed, from, to) in cases {
        let line = well_formed.replacen(from, to, 1);

        // Act
        let unchanged = decode_message_from_host(well_formed);
        let result = decode_message_from_host(&line);

        // Assert
        assert_ne!(line, well_formed, "case: {case}: the line does not hold what the case changes");
        assert!(unchanged.is_ok(), "case: {case}: the line does not decode before it is changed: {:?}", unchanged.as_ref().map(|_| ()));
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {:?}", result.as_ref().map(|_| ()));
    }
}

/// Covers SYNTAX-092: far more pieces than a document has decode one by one.
#[test]
fn decode_message_from_host_when_an_unnecessary_code_response_is_huge_should_decode_every_piece() {
    // Arrange
    let piece_count = 20_000_usize;
    let pieces: Vec<String> = (0..piece_count).map(|number| format!(r#"{{"start":{},"length":5,"kind":"redundantCast"}}"#, number * 10)).collect();
    let line = UNNECESSARY_CODE_LINE.replace(r#"{"start":3,"length":13,"kind":"unusedUsing"}"#, &pieces.join(","));

    // Act
    let decoded = decode_message_from_host(&line);

    // Assert
    let message = decoded.expect("a huge but well-formed answer decodes");
    let written = serde_json::to_value(&message).expect("a message can be written");
    let ranges = written.pointer("/body/outcome/ranges").and_then(Value::as_array).expect("the answer has its pieces");
    assert_eq!(ranges.len(), piece_count);
    assert_eq!(ranges.last().and_then(|range| range.get("start")?.as_u64()), u64::try_from((piece_count - 1) * 10).ok());
}

/// Covers SYNTAX-092: both requests are read as the frontend writes them, each value of a flag as itself.
#[test]
fn message_to_host_when_line_is_a_request_about_coloring_should_keep_every_value() {
    // Arrange
    let cases = [
        ("unnecessary code", UNNECESSARY_CODE_REQUEST.to_owned()),
        (
            "unnecessary code with the largest values",
            r#"{"type":"unnecessaryCodeRequest","body":{"requestId":18446744073709551615,"path":"é𝄞","version":18446744073709551615}}"#.to_owned(),
        ),
        ("colors without regular expressions", CLASSIFY_REQUEST.to_owned()),
        ("colors without JSON", CLASSIFY_REQUEST.replace(r#"Expressions":false,"colorizeJson":true"#, r#"Expressions":true,"colorizeJson":false"#)),
        ("colors with both", CLASSIFY_REQUEST.replace("false", "true")),
        ("colors with neither", CLASSIFY_REQUEST.replace("true", "false")),
    ];

    for (case, line) in cases {
        // Act
        let decoded = serde_json::from_str::<MessageToHost>(&line);

        // Assert
        let written = decoded.and_then(|message| serde_json::to_value(&message)).map_err(|error| error.to_string());
        let sent: Value = serde_json::from_str(&line).expect("the line is JSON");
        assert_eq!(written, Ok(sent), "case: {case}");
    }
}

/// Covers SYNTAX-092: a request that leaves something out or says more than the protocol defines is not a request, so that no side can rely on a default that
/// the other one does not know.
#[test]
fn message_to_host_when_a_request_about_coloring_is_malformed_should_be_refused() {
    // Arrange
    let cases = [
        ("no version", UNNECESSARY_CODE_REQUEST, r#","version":4"#, ""),
        ("no path", UNNECESSARY_CODE_REQUEST, r#""path":"C:/Sample/Shelf.cs","#, ""),
        ("a path that is null", UNNECESSARY_CODE_REQUEST, r#""C:/Sample/Shelf.cs""#, "null"),
        ("a negative version", UNNECESSARY_CODE_REQUEST, r#""version":4"#, r#""version":-4"#),
        ("a range, as colors have", UNNECESSARY_CODE_REQUEST, r#""version":4"#, r#""version":4,"start":0,"end":9"#),
        ("no flag for regular expressions", CLASSIFY_REQUEST, r#""colorizeRegularExpressions":false,"#, ""),
        ("no flag for JSON", CLASSIFY_REQUEST, r#","colorizeJson":true"#, ""),
        ("neither flag, as in version 15", CLASSIFY_REQUEST, r#","colorizeRegularExpressions":false,"colorizeJson":true"#, ""),
        ("a flag that is a number", CLASSIFY_REQUEST, r#""colorizeJson":true"#, r#""colorizeJson":1"#),
        ("a flag that is null", CLASSIFY_REQUEST, r#""colorizeJson":true"#, r#""colorizeJson":null"#),
        ("a flag that is text", CLASSIFY_REQUEST, r#""colorizeRegularExpressions":false"#, r#""colorizeRegularExpressions":"false""#),
    ];

    for (case, well_formed, from, to) in cases {
        let line = well_formed.replacen(from, to, 1);

        // Act
        let unchanged = serde_json::from_str::<MessageToHost>(well_formed);
        let result = serde_json::from_str::<MessageToHost>(&line);

        // Assert
        assert_ne!(line, well_formed, "case: {case}: the line does not hold what the case changes");
        assert!(unchanged.is_ok(), "case: {case}: the line is not read before it is changed: {:?}", unchanged.as_ref().map(|_| ()));
        assert!(result.is_err(), "case: {case}: the line was read");
    }
}
