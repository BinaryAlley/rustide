//! Tests for the messages that format code (FORMAT-019 to FORMAT-021 in specs/editor/formatting.md), as lines of JSON: what is written on the wire is the
//! contract with the language host, whatever the types on either side are called.

use rustide_host_protocol::{MessageToHost, ProtocolError, decode_message_from_host};
use serde_json::Value;

/// A well-formed answer with one edit.
const FORMATTED_LINE: &str = r#"{"type":"formatResponse","body":{"requestId":7,"outcome":{"kind":"formatted","edits":[{"start":3,"end":5,"text":"\n    "}]}}}"#;

/// The one edit of [`FORMATTED_LINE`].
const EDIT: &str = r#"{"start":3,"end":5,"text":"\n    "}"#;

/// A well-formed answer of a language host that could not format the document.
const FAILED_LINE: &str = r#"{"type":"formatResponse","body":{"requestId":7,"outcome":{"kind":"failed","message":"no formatting"}}}"#;

/// A well-formed request to format a selection.
const FORMAT_REQUEST: &str = concat!(
    r#"{"type":"formatRequest","body":{"requestId":7,"path":"C:/Sample/Shelf.cs","version":4,"scope":{"kind":"range","start":3,"end":9},"#,
    r#""style":{"indentSize":4,"tabSize":8,"usesTabs":false,"lineEnding":"\r\n"}}}"#,
);

/// The scope of [`FORMAT_REQUEST`].
const SCOPE: &str = r#"{"kind":"range","start":3,"end":9}"#;

/// Covers FORMAT-020: every ending is read, and written again with the same fields and values.
#[test]
fn decode_message_from_host_when_line_is_a_format_response_should_keep_every_value() {
    // Arrange
    let two = format!("{EDIT},{EDIT}");
    let cases = [
        ("an edit", FORMATTED_LINE.to_owned()),
        ("the same edit twice", FORMATTED_LINE.replace(EDIT, &two)),
        ("no edits", FORMATTED_LINE.replace(EDIT, "")),
        ("an edit that only deletes", FORMATTED_LINE.replace(r"\n    ", "")),
        ("the largest places", FORMATTED_LINE.replace(r#""start":3,"end":5"#, r#""start":4294967295,"end":4294967295"#)),
        ("an edit that ends before it starts", FORMATTED_LINE.replace(r#""end":5"#, r#""end":0"#)),
        ("a text of other characters", FORMATTED_LINE.replace(r"\n    ", r"é𝄞\r\t\u0000")),
        ("a text of a megabyte", FORMATTED_LINE.replace(r"\n    ", &" ".repeat(1_048_576))),
        ("cancelled", r#"{"type":"formatResponse","body":{"requestId":18446744073709551615,"outcome":{"kind":"cancelled"}}}"#.to_owned()),
        ("failed", FAILED_LINE.replace("no formatting", r"é𝄞\u0000")),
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

/// Covers FORMAT-020: an answer that is not a message of this version is refused whole. Each case is a well-formed line with one thing changed, so that nothing
/// but the change can be what is refused.
#[test]
fn decode_message_from_host_when_a_format_response_is_malformed_should_return_invalid_message() {
    // Arrange
    let deep_nesting = format!(r#""edits":[{}{},{{"#, "[".repeat(1_000), "]".repeat(1_000));
    let two_messages = format!("}}}}{FORMATTED_LINE}");
    let cases = [
        ("an edit without its start", FORMATTED_LINE, r#""start":3,"#, ""),
        ("an edit without its end", FORMATTED_LINE, r#""end":5,"#, ""),
        ("an edit without its text", FORMATTED_LINE, r#","text":"\n    ""#, ""),
        ("an edit with a length", FORMATTED_LINE, r#""end":5"#, r#""end":5,"length":2"#),
        ("an edit with its start twice", FORMATTED_LINE, r#""start":3"#, r#""start":3,"start":4"#),
        ("a negative start", FORMATTED_LINE, r#""start":3"#, r#""start":-3"#),
        ("a start past 32 bits", FORMATTED_LINE, r#""start":3"#, r#""start":4294967296"#),
        ("a start that is text", FORMATTED_LINE, r#""start":3"#, r#""start":"3""#),
        ("a negative end", FORMATTED_LINE, r#""end":5"#, r#""end":-5"#),
        ("an end past 32 bits", FORMATTED_LINE, r#""end":5"#, r#""end":4294967296"#),
        ("an end that is not whole", FORMATTED_LINE, r#""end":5"#, r#""end":5.5"#),
        ("a text that is null", FORMATTED_LINE, r#""text":"\n    ""#, r#""text":null"#),
        ("a text that is half a character", FORMATTED_LINE, r"\n    ", r"\uD834"),
        ("an edit that is null", FORMATTED_LINE, r#""edits":[{"#, r#""edits":[null,{"#),
        ("edits nested 1,000 levels deep", FORMATTED_LINE, r#""edits":[{"#, &deep_nesting),
        ("an outcome without its edits", FORMATTED_LINE, r#""edits":["#, r#""ranges":["#),
        ("the outcome of a completion", FORMATTED_LINE, r#""kind":"formatted""#, r#""kind":"committed""#),
        ("an outcome in other letters", FORMATTED_LINE, r#""kind":"formatted""#, r#""kind":"Formatted""#),
        ("a formatted outcome with a message", FORMATTED_LINE, r#""kind":"formatted""#, r#""kind":"formatted","message":"m""#),
        ("a formatted outcome with a caret", FORMATTED_LINE, r#""kind":"formatted""#, r#""kind":"formatted","caret":3"#),
        ("no request", FORMATTED_LINE, r#""requestId":7,"#, ""),
        ("a request past 64 bits", FORMATTED_LINE, r#""requestId":7"#, r#""requestId":18446744073709551616"#),
        ("a field the protocol does not define", FORMATTED_LINE, r#""requestId":7"#, r#""requestId":7,"version":4"#),
        ("a type in other letters", FORMATTED_LINE, "formatResponse", "FormatResponse"),
        ("a truncated line", FORMATTED_LINE, r#","text":"\n    "}]}}}"#, r#","te"#),
        ("two messages on one line", FORMATTED_LINE, "}}}", &two_messages),
        ("a failure without its message", FAILED_LINE, r#","message":"no formatting""#, ""),
        ("a failure with edits", FAILED_LINE, r#""kind":"failed""#, r#""kind":"failed","edits":[]"#),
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

/// Covers FORMAT-019: the request is read as the frontend writes it, with each scope, each character and each line ending.
#[test]
fn message_to_host_when_line_is_a_format_request_should_keep_every_value() {
    // Arrange
    let cases = [
        ("a selection", FORMAT_REQUEST.to_owned()),
        ("the whole document", FORMAT_REQUEST.replace(SCOPE, r#"{"kind":"document"}"#)),
        ("a pasted text", FORMAT_REQUEST.replace(SCOPE, r#"{"kind":"pasted","start":0,"end":4294967295}"#)),
        ("a typed semicolon", FORMAT_REQUEST.replace(SCOPE, r#"{"kind":"typed","character":";","end":9}"#)),
        ("a typed closing brace", FORMAT_REQUEST.replace(SCOPE, r#"{"kind":"typed","character":"}","end":9}"#)),
        ("a typed opening brace", FORMAT_REQUEST.replace(SCOPE, r#"{"kind":"typed","character":"{","end":9}"#)),
        ("Enter", FORMAT_REQUEST.replace(SCOPE, r#"{"kind":"typed","character":"\n","end":9}"#)),
        ("tabs", FORMAT_REQUEST.replace(r#""usesTabs":false"#, r#""usesTabs":true"#)),
        ("line feeds", FORMAT_REQUEST.replace(r"\r\n", r"\n")),
        ("carriage returns", FORMAT_REQUEST.replace(r"\r\n", r"\r")),
        ("the smallest sizes", FORMAT_REQUEST.replace(r#""indentSize":4,"tabSize":8"#, r#""indentSize":1,"tabSize":1"#)),
        ("the largest sizes", FORMAT_REQUEST.replace(r#""indentSize":4,"tabSize":8"#, r#""indentSize":64,"tabSize":64"#)),
        (
            "the largest numbers",
            FORMAT_REQUEST.replace(r#""requestId":7"#, r#""requestId":18446744073709551615"#).replace(":4,\"scope", ":18446744073709551615,\"scope"),
        ),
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

/// Covers FORMAT-019: a request that leaves something out or says more than the protocol defines is not a request.
#[test]
fn message_to_host_when_a_format_request_is_malformed_should_be_refused() {
    // Arrange
    let cases = [
        ("no request number", r#""requestId":7,"#, ""),
        ("no path", r#""path":"C:/Sample/Shelf.cs","#, ""),
        ("no version", r#""version":4,"#, ""),
        ("no scope", r#""scope":{"kind":"range","start":3,"end":9},"#, ""),
        ("a scope that is null", SCOPE, "null"),
        ("a scope without its kind", r#""kind":"range","#, ""),
        ("a scope the protocol does not define", r#""kind":"range""#, r#""kind":"line""#),
        ("a selection without its start", r#""start":3,"#, ""),
        ("a selection without its end", r#","end":9"#, ""),
        ("a selection with a negative start", r#""start":3"#, r#""start":-3"#),
        ("a selection with a character", SCOPE, r#"{"kind":"range","start":3,"end":9,"character":";"}"#),
        ("a pasted text without its end", SCOPE, r#"{"kind":"pasted","start":3}"#),
        ("a typed character without its place", SCOPE, r#"{"kind":"typed","character":";"}"#),
        ("a typed character with a start", SCOPE, r#"{"kind":"typed","character":";","start":8,"end":9}"#),
        ("a place without its typed character", SCOPE, r#"{"kind":"typed","end":9}"#),
        ("two typed characters", SCOPE, r#"{"kind":"typed","character":";;","end":9}"#),
        ("no typed character", SCOPE, r#"{"kind":"typed","character":"","end":9}"#),
        ("no style", r#","style":{"indentSize":4,"tabSize":8,"usesTabs":false,"lineEnding":"\r\n"}"#, ""),
        ("a style without its indentation", r#""indentSize":4,"#, ""),
        ("a style without the width of tabs", r#""tabSize":8,"#, ""),
        ("a style that does not say whether it uses tabs", r#""usesTabs":false,"#, ""),
        ("a style without its line ending", r#","lineEnding":"\r\n""#, ""),
        ("a negative indentation", r#""indentSize":4"#, r#""indentSize":-4"#),
        ("a use of tabs that is a number", r#""usesTabs":false"#, r#""usesTabs":0"#),
        ("a line ending that is null", r#""lineEnding":"\r\n""#, r#""lineEnding":null"#),
        ("a line ending the protocol does not define", r#""lineEnding":"\r\n""#, r#""lineEnding":"\n\r""#),
        ("a style that says more", r#""usesTabs":false"#, r#""usesTabs":false,"trimsLines":true"#),
        ("a field the protocol does not define", r#""requestId":7"#, r#""requestId":7,"position":4"#),
    ];

    for (case, from, to) in cases {
        let line = FORMAT_REQUEST.replacen(from, to, 1);

        // Act
        let unchanged = serde_json::from_str::<MessageToHost>(FORMAT_REQUEST);
        let result = serde_json::from_str::<MessageToHost>(&line);

        // Assert
        assert_ne!(line, FORMAT_REQUEST, "case: {case}: the line does not hold what the case changes");
        assert!(unchanged.is_ok(), "case: {case}: the line is not read before it is changed: {:?}", unchanged.as_ref().map(|_| ()));
        assert!(result.is_err(), "case: {case}: the line was read");
    }
}
