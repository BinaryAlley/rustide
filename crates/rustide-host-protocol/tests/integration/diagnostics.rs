//! Tests for the messages about the errors, warnings and messages of a document (DIAG-040 to DIAG-043 in specs/editor/diagnostics.md), as lines of JSON: what
//! is written on the wire is the contract with the language host, whatever the types on either side are called.

use rustide_host_protocol::{MessageToHost, ProtocolError, decode_message_from_host};
use serde_json::Value;

/// A well-formed answer with one error.
const DIAGNOSTICS_LINE: &str = concat!(
    r#"{"type":"diagnosticsResponse","body":{"requestId":7,"outcome":{"kind":"completed","diagnostics":[{"start":3,"length":13,"id":"CS0103","#,
    r#""severity":"error","message":"no such name","helpAddress":"https://example.com/CS0103"}],"omittedCount":0,"isSyntaxOnly":false}}}"#,
);

/// The one error of [`DIAGNOSTICS_LINE`].
const DIAGNOSTIC: &str = r#"{"start":3,"length":13,"id":"CS0103","severity":"error","message":"no such name","helpAddress":"https://example.com/CS0103"}"#;

/// A well-formed answer of a language host that could not analyze the document.
const FAILED_LINE: &str = r#"{"type":"diagnosticsResponse","body":{"requestId":7,"outcome":{"kind":"failed","message":"no analysis"}}}"#;

/// A well-formed request for the diagnostics of a document.
const DIAGNOSTICS_REQUEST: &str = r#"{"type":"diagnosticsRequest","body":{"requestId":7,"path":"C:/Sample/Shelf.cs","version":4}}"#;

/// Covers DIAG-041 and DIAG-042: every severity and every ending is read, and written again with the same fields and values.
#[test]
fn decode_message_from_host_when_line_is_a_diagnostics_response_should_keep_every_value() {
    // Arrange
    let long_message = "m".repeat(10_000);
    let two = format!("{DIAGNOSTIC},{DIAGNOSTIC}");
    let cases = [
        ("an error", DIAGNOSTICS_LINE.to_owned()),
        ("a warning", DIAGNOSTICS_LINE.replace(r#""severity":"error""#, r#""severity":"warning""#)),
        ("a message", DIAGNOSTICS_LINE.replace(r#""severity":"error""#, r#""severity":"message""#)),
        ("no help", DIAGNOSTICS_LINE.replace(r#""https://example.com/CS0103""#, "null")),
        ("an empty range", DIAGNOSTICS_LINE.replace(r#""length":13"#, r#""length":0"#)),
        ("the largest values", DIAGNOSTICS_LINE.replace(r#""start":3,"length":13"#, r#""start":4294967295,"length":4294967295"#)),
        ("the largest number of others", DIAGNOSTICS_LINE.replace(r#""omittedCount":0"#, r#""omittedCount":4294967295"#)),
        ("syntax only", DIAGNOSTICS_LINE.replace(r#""isSyntaxOnly":false"#, r#""isSyntaxOnly":true"#)),
        ("a message of several lines and characters", DIAGNOSTICS_LINE.replace("no such name", r"é𝄞\r\n\t\u0000")),
        ("a message as long as it may be", DIAGNOSTICS_LINE.replace("no such name", &long_message)),
        ("the same twice", DIAGNOSTICS_LINE.replace(DIAGNOSTIC, &two)),
        ("nothing", DIAGNOSTICS_LINE.replace(DIAGNOSTIC, "")),
        ("cancelled", r#"{"type":"diagnosticsResponse","body":{"requestId":18446744073709551615,"outcome":{"kind":"cancelled"}}}"#.to_owned()),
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

/// Covers DIAG-041 and DIAG-042: an answer that is not a message of this version is refused whole. Each case is a well-formed line with one thing changed, so
/// that nothing but the change can be what is refused.
#[test]
fn decode_message_from_host_when_a_diagnostics_response_is_malformed_should_return_invalid_message() {
    // Arrange
    let deep_nesting = format!(r#""diagnostics":[{}{},{{"#, "[".repeat(1_000), "]".repeat(1_000));
    let long_number = format!(r#""start":{}"#, "7".repeat(1_048_576));
    let two_messages = format!("}}}}{DIAGNOSTICS_LINE}");
    let cases = [
        ("a severity the protocol does not define", DIAGNOSTICS_LINE, r#""severity":"error""#, r#""severity":"hidden""#),
        ("a severity in other letters", DIAGNOSTICS_LINE, r#""severity":"error""#, r#""severity":"Error""#),
        ("a severity that is a number", DIAGNOSTICS_LINE, r#""severity":"error""#, r#""severity":3"#),
        ("a severity that is null", DIAGNOSTICS_LINE, r#""severity":"error""#, r#""severity":null"#),
        ("a diagnostic without its severity", DIAGNOSTICS_LINE, r#""severity":"error","#, ""),
        ("a diagnostic without its start", DIAGNOSTICS_LINE, r#""start":3,"#, ""),
        ("a diagnostic without its length", DIAGNOSTICS_LINE, r#""length":13,"#, ""),
        ("a diagnostic without its id", DIAGNOSTICS_LINE, r#""id":"CS0103","#, ""),
        ("a diagnostic without its message", DIAGNOSTICS_LINE, r#""message":"no such name","#, ""),
        ("a diagnostic that does not say that it has no help", DIAGNOSTICS_LINE, r#","helpAddress":"https://example.com/CS0103""#, ""),
        ("a diagnostic with an end", DIAGNOSTICS_LINE, r#""length":13"#, r#""length":13,"end":16"#),
        ("a diagnostic with its start twice", DIAGNOSTICS_LINE, r#""start":3"#, r#""start":3,"start":4"#),
        ("a negative start", DIAGNOSTICS_LINE, r#""start":3"#, r#""start":-3"#),
        ("a start past 32 bits", DIAGNOSTICS_LINE, r#""start":3"#, r#""start":4294967296"#),
        ("a start of a megabyte of digits", DIAGNOSTICS_LINE, r#""start":3"#, &long_number),
        ("a start that is text", DIAGNOSTICS_LINE, r#""start":3"#, r#""start":"3""#),
        ("a negative length", DIAGNOSTICS_LINE, r#""length":13"#, r#""length":-13"#),
        ("a length past 32 bits", DIAGNOSTICS_LINE, r#""length":13"#, r#""length":4294967296"#),
        ("a length that is not whole", DIAGNOSTICS_LINE, r#""length":13"#, r#""length":13.5"#),
        ("an id that is a number", DIAGNOSTICS_LINE, r#""id":"CS0103""#, r#""id":103"#),
        ("an id that is null", DIAGNOSTICS_LINE, r#""id":"CS0103""#, r#""id":null"#),
        ("a message that is null", DIAGNOSTICS_LINE, r#""message":"no such name""#, r#""message":null"#),
        ("a message that is half a character", DIAGNOSTICS_LINE, "no such name", r"\uD834"),
        ("a help address that is a number", DIAGNOSTICS_LINE, r#""https://example.com/CS0103""#, "103"),
        ("a diagnostic that is null", DIAGNOSTICS_LINE, r#""diagnostics":[{"#, r#""diagnostics":[null,{"#),
        ("diagnostics nested 1,000 levels deep", DIAGNOSTICS_LINE, r#""diagnostics":[{"#, &deep_nesting),
        ("an outcome without its diagnostics", DIAGNOSTICS_LINE, r#""diagnostics":["#, r#""ranges":["#),
        ("an outcome that does not say whether there are others", DIAGNOSTICS_LINE, r#","omittedCount":0"#, ""),
        ("a negative number of others", DIAGNOSTICS_LINE, r#""omittedCount":0"#, r#""omittedCount":-1"#),
        ("a number of others past 32 bits", DIAGNOSTICS_LINE, r#""omittedCount":0"#, r#""omittedCount":4294967296"#),
        ("an outcome that does not say whether it is about syntax only", DIAGNOSTICS_LINE, r#","isSyntaxOnly":false"#, ""),
        ("a flag for syntax that is a number", DIAGNOSTICS_LINE, r#""isSyntaxOnly":false"#, r#""isSyntaxOnly":0"#),
        ("the outcome of colors", DIAGNOSTICS_LINE, r#""kind":"completed""#, r#""kind":"classified""#),
        ("a completed outcome with a message", DIAGNOSTICS_LINE, r#""kind":"completed""#, r#""kind":"completed","message":"m""#),
        ("no request", DIAGNOSTICS_LINE, r#""requestId":7,"#, ""),
        ("a negative request", DIAGNOSTICS_LINE, r#""requestId":7"#, r#""requestId":-7"#),
        ("a request past 64 bits", DIAGNOSTICS_LINE, r#""requestId":7"#, r#""requestId":18446744073709551616"#),
        ("a field the protocol does not define", DIAGNOSTICS_LINE, r#""requestId":7"#, r#""requestId":7,"version":4"#),
        ("a type in other letters", DIAGNOSTICS_LINE, "diagnosticsResponse", "DiagnosticsResponse"),
        ("a truncated line", DIAGNOSTICS_LINE, r#","omittedCount":0,"isSyntaxOnly":false}}}"#, r#","omit"#),
        ("two messages on one line", DIAGNOSTICS_LINE, "}}}", &two_messages),
        ("a failure without its message", FAILED_LINE, r#","message":"no analysis""#, ""),
        ("a failure whose message is half a character", FAILED_LINE, "no analysis", r"\uD834"),
        ("a failure with diagnostics", FAILED_LINE, r#""kind":"failed""#, r#""kind":"failed","diagnostics":[]"#),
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

/// Covers DIAG-042: an answer that breaks the limits of the protocol is still a message, because the frontend applies the limits again by itself.
#[test]
fn decode_message_from_host_when_a_diagnostics_response_is_past_the_limits_should_decode_every_diagnostic() {
    // Arrange
    let diagnostic_count = 10_000_usize;
    let diagnostics: Vec<String> = (0..diagnostic_count).map(|number| DIAGNOSTIC.replace(r#""start":3"#, &format!(r#""start":{}"#, number * 10))).collect();
    let long_message = "m".repeat(1_048_576);
    let line = DIAGNOSTICS_LINE.replace(DIAGNOSTIC, &diagnostics.join(",")).replacen("no such name", &long_message, 1);

    // Act
    let decoded = decode_message_from_host(&line);

    // Assert
    let message = decoded.expect("a huge but well-formed answer decodes");
    let written = serde_json::to_value(&message).expect("a message can be written");
    let read = written.pointer("/body/outcome/diagnostics").and_then(Value::as_array).expect("the answer has its diagnostics");
    assert_eq!(read.len(), diagnostic_count);
    assert_eq!(read.first().and_then(|first| first.get("message")?.as_str()).map(str::len), Some(long_message.len()));
    assert_eq!(read.last().and_then(|last| last.get("start")?.as_u64()), u64::try_from((diagnostic_count - 1) * 10).ok());
}

/// Covers DIAG-040: the request is read as the frontend writes it.
#[test]
fn message_to_host_when_line_is_a_diagnostics_request_should_keep_every_value() {
    // Arrange
    let cases = [
        ("a usual one", DIAGNOSTICS_REQUEST),
        ("the largest values", r#"{"type":"diagnosticsRequest","body":{"requestId":18446744073709551615,"path":"é𝄞","version":18446744073709551615}}"#),
    ];

    for (case, line) in cases {
        // Act
        let decoded = serde_json::from_str::<MessageToHost>(line);

        // Assert
        let written = decoded.and_then(|message| serde_json::to_value(&message)).map_err(|error| error.to_string());
        let sent: Value = serde_json::from_str(line).expect("the line is JSON");
        assert_eq!(written, Ok(sent), "case: {case}");
    }
}

/// Covers DIAG-040: a request that leaves something out or says more than the protocol defines is not a request.
#[test]
fn message_to_host_when_a_diagnostics_request_is_malformed_should_be_refused() {
    // Arrange
    let cases = [
        ("no request number", r#""requestId":7,"#, ""),
        ("no version", r#","version":4"#, ""),
        ("no path", r#""path":"C:/Sample/Shelf.cs","#, ""),
        ("a path that is null", r#""C:/Sample/Shelf.cs""#, "null"),
        ("a negative version", r#""version":4"#, r#""version":-4"#),
        ("a version that is text", r#""version":4"#, r#""version":"4""#),
        ("a range, as colors have", r#""version":4"#, r#""version":4,"start":0,"end":9"#),
    ];

    for (case, from, to) in cases {
        let line = DIAGNOSTICS_REQUEST.replacen(from, to, 1);

        // Act
        let unchanged = serde_json::from_str::<MessageToHost>(DIAGNOSTICS_REQUEST);
        let result = serde_json::from_str::<MessageToHost>(&line);

        // Assert
        assert_ne!(line, DIAGNOSTICS_REQUEST, "case: {case}: the line does not hold what the case changes");
        assert!(unchanged.is_ok(), "case: {case}: the line is not read before it is changed: {:?}", unchanged.as_ref().map(|_| ()));
        assert!(result.is_err(), "case: {case}: the line was read");
    }
}
