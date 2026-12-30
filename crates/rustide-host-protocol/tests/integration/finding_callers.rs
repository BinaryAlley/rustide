//! Tests for the messages that ask which methods use a member (REFHINT-033 in specs/editor/reference-hints.md), as lines of JSON: what is written on the wire
//! is the contract with the language host, whatever the types on either side are called.

use rustide_host_protocol::{MessageToHost, ProtocolError, decode_message_from_host};
use serde_json::Value;

/// A well-formed request.
const REQUEST: &str = concat!(
    r#"{"type":"findCallersRequest","body":{"requestId":7,"path":"C:/Sample/é𝄞.cs","version":4,"position":13,"#,
    r#""projectPaths":["C:/Sample/Tests.csproj","C:/Sample/é𝄞.csproj"]}}"#,
);

/// The projects of [`REQUEST`].
const PROJECTS: &str = r#"["C:/Sample/Tests.csproj","C:/Sample/é𝄞.csproj"]"#;

/// A well-formed answer with one method.
const COMPLETED_LINE: &str = concat!(
    r#"{"type":"findCallersResponse","body":{"requestId":7,"outcome":{"kind":"completed","callers":["#,
    r#"{"projectPath":"C:/Sample/Tests.csproj","typeName":"Sample.ShelfTests.Inner","methodName":"Holds"}]}}}"#,
);

/// The method of [`COMPLETED_LINE`].
const CALLER: &str = r#"{"projectPath":"C:/Sample/Tests.csproj","typeName":"Sample.ShelfTests.Inner","methodName":"Holds"}"#;

/// A well-formed answer of a language host that could not look for the methods.
const FAILED_LINE: &str = r#"{"type":"findCallersResponse","body":{"requestId":7,"outcome":{"kind":"failed","message":"no compilation"}}}"#;

/// A well-formed answer to a request that was cancelled.
const CANCELLED_LINE: &str = r#"{"type":"findCallersResponse","body":{"requestId":7,"outcome":{"kind":"cancelled"}}}"#;

/// Covers REFHINT-033: every ending is read, and written again with the same fields and values, however large they are.
#[test]
fn decode_message_from_host_when_line_is_a_find_callers_response_should_keep_every_value() {
    // Arrange
    let same_method_twice = format!("{CALLER},{CALLER}");
    let many = vec![CALLER; 100_000].join(",");
    let cases = [
        ("one method", COMPLETED_LINE.to_owned()),
        ("no method", COMPLETED_LINE.replace(CALLER, "")),
        ("the same method twice", COMPLETED_LINE.replace(CALLER, &same_method_twice)),
        ("100,000 methods", COMPLETED_LINE.replace(CALLER, &many)),
        ("names of other characters", COMPLETED_LINE.replace("Holds", r"é𝄞\u0000\r\n")),
        ("empty names", COMPLETED_LINE.replace("Holds", "").replace("Sample.ShelfTests.Inner", "")),
        ("a name of a megabyte", COMPLETED_LINE.replace("Holds", &"a".repeat(1_048_576))),
        ("the largest request number", CANCELLED_LINE.replace(":7", ":18446744073709551615")),
        ("failed", FAILED_LINE.replace("no compilation", r"é𝄞\u0000")),
    ];

    for (case, line) in cases {
        // Act
        let decoded = decode_message_from_host(&line);

        // Assert
        let written = decoded.map_err(|error| error.to_string()).and_then(|message| serde_json::to_value(&message).map_err(|error| error.to_string()));
        let sent: Value = serde_json::from_str(&line).expect("the line is JSON");
        assert!(written == Ok(sent), "case: {case}: the values are not the same");
    }
}

/// Covers REFHINT-033: an answer that is not a message of this version is refused whole.
#[test]
fn decode_message_from_host_when_a_find_callers_response_is_malformed_should_return_invalid_message() {
    // Arrange
    let deep_nesting = format!(r#""callers":[{}{},{{"#, "[".repeat(1_000), "]".repeat(1_000));
    let two_messages = format!("}}}}}}{COMPLETED_LINE}");
    let cases = [
        ("a method without its project", COMPLETED_LINE, r#""projectPath":"C:/Sample/Tests.csproj","#, ""),
        ("a method without its type", COMPLETED_LINE, r#""typeName":"Sample.ShelfTests.Inner","#, ""),
        ("a method without its name", COMPLETED_LINE, r#","methodName":"Holds""#, ""),
        ("a project that is null", COMPLETED_LINE, r#""C:/Sample/Tests.csproj""#, "null"),
        ("a type that is a list", COMPLETED_LINE, r#""Sample.ShelfTests.Inner""#, r#"["Sample"]"#),
        ("a name that is a number", COMPLETED_LINE, r#""Holds""#, "3"),
        ("a name that is half a character", COMPLETED_LINE, "Holds", r"\uD834"),
        ("a method with its name twice", COMPLETED_LINE, r#""methodName":"Holds""#, r#""methodName":"Holds","methodName":"Runs""#),
        ("a method with its line", COMPLETED_LINE, r#""methodName":"Holds""#, r#""methodName":"Holds","line":3"#),
        ("a method that is null", COMPLETED_LINE, r#""callers":[{"#, r#""callers":[null,{"#),
        ("methods nested 1,000 levels deep", COMPLETED_LINE, r#""callers":[{"#, deep_nesting.as_str()),
        ("no methods at all", COMPLETED_LINE, r#""callers":["#, r#""methods":["#),
        ("a completed outcome with a message", COMPLETED_LINE, r#""kind":"completed""#, r#""kind":"completed","message":"m""#),
        ("a completed outcome with a number", COMPLETED_LINE, r#""kind":"completed""#, r#""kind":"completed","count":1"#),
        ("an outcome in other letters", COMPLETED_LINE, r#""kind":"completed""#, r#""kind":"Completed""#),
        ("an outcome without its kind", COMPLETED_LINE, r#""kind":"completed","#, ""),
        ("no request", COMPLETED_LINE, r#""requestId":7,"#, ""),
        ("a request that is text", COMPLETED_LINE, r#""requestId":7"#, r#""requestId":"7""#),
        ("a negative request", COMPLETED_LINE, r#""requestId":7"#, r#""requestId":-7"#),
        ("a request past 64 bits", COMPLETED_LINE, r#""requestId":7"#, r#""requestId":18446744073709551616"#),
        ("a field the protocol does not define", COMPLETED_LINE, r#""requestId":7"#, r#""requestId":7,"version":4"#),
        ("the type of another answer", COMPLETED_LINE, "findCallersResponse", "countReferencesResponse"),
        ("a type in other letters", COMPLETED_LINE, "findCallersResponse", "FindCallersResponse"),
        ("a truncated line", COMPLETED_LINE, r#""methodName":"Holds"}]}}}"#, r#""methodN"#),
        ("two messages on one line", COMPLETED_LINE, "}}}", two_messages.as_str()),
        ("a failure without its message", FAILED_LINE, r#","message":"no compilation""#, ""),
        ("a failure with methods", FAILED_LINE, r#""failed""#, r#""failed","callers":[]"#),
        ("a cancelled request with methods", CANCELLED_LINE, r#""kind":"cancelled""#, r#""kind":"cancelled","callers":[]"#),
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

/// Covers REFHINT-033: the request is read as the frontend writes it, however many projects it names.
#[test]
fn message_to_host_when_line_is_a_find_callers_request_should_keep_every_value() {
    // Arrange
    let many = format!("[{}]", vec![r#""C:/Sample/Tests.csproj""#; 10_000].join(","));
    let cases = [
        ("two projects", REQUEST.to_owned()),
        ("no project", REQUEST.replace(PROJECTS, "[]")),
        ("10,000 projects", REQUEST.replace(PROJECTS, &many)),
        ("an empty path of a project", REQUEST.replace(PROJECTS, r#"[""]"#)),
        (
            "the largest numbers",
            REQUEST
                .replace(r#""requestId":7"#, r#""requestId":18446744073709551615"#)
                .replace(r#""version":4"#, r#""version":18446744073709551615"#)
                .replace(r#""position":13"#, r#""position":4294967295"#),
        ),
    ];

    for (case, line) in cases {
        // Act
        let decoded = serde_json::from_str::<MessageToHost>(&line);

        // Assert
        let written = decoded.and_then(|message| serde_json::to_value(&message)).map_err(|error| error.to_string());
        let sent: Value = serde_json::from_str(&line).expect("the line is JSON");
        assert!(written == Ok(sent), "case: {case}: the values are not the same");
    }
}

/// Covers REFHINT-033: a request that leaves something out or says more than the protocol defines is not a request.
#[test]
fn message_to_host_when_a_find_callers_request_is_malformed_should_be_refused() {
    // Arrange
    let cases = [
        ("no request number", r#""requestId":7,"#, ""),
        ("a negative request number", r#""requestId":7"#, r#""requestId":-7"#),
        ("a request number that is null", r#""requestId":7"#, r#""requestId":null"#),
        ("no path", r#""path":"C:/Sample/é𝄞.cs","#, ""),
        ("a path that is null", r#""C:/Sample/é𝄞.cs""#, "null"),
        ("no version", r#""version":4,"#, ""),
        ("a version that is text", r#""version":4"#, r#""version":"4""#),
        ("no position", r#""position":13,"#, ""),
        ("a negative position", r#""position":13"#, r#""position":-1"#),
        ("a position past 32 bits", r#""position":13"#, r#""position":4294967296"#),
        ("a position that is not whole", r#""position":13"#, r#""position":1.5"#),
        ("no projects", r#","projectPaths":["C:/Sample/Tests.csproj","C:/Sample/é𝄞.csproj"]"#, ""),
        ("projects that are null", PROJECTS, "null"),
        ("one project in place of a list", PROJECTS, r#""C:/Sample/Tests.csproj""#),
        ("a project that is null", PROJECTS, "[null]"),
        ("a project that is a number", PROJECTS, "[1]"),
        ("a limit, which only counting has", r#""requestId":7"#, r#""requestId":7,"limit":99"#),
        ("a field that comes twice", r#""version":4"#, r#""version":4,"version":5"#),
    ];

    for (case, from, to) in cases {
        let line = REQUEST.replacen(from, to, 1);

        // Act
        let unchanged = serde_json::from_str::<MessageToHost>(REQUEST);
        let result = serde_json::from_str::<MessageToHost>(&line);

        // Assert
        assert_ne!(line, REQUEST, "case: {case}: the line does not hold what the case changes");
        assert!(unchanged.is_ok(), "case: {case}: the line is not read before it is changed: {:?}", unchanged.as_ref().map(|_| ()));
        assert!(result.is_err(), "case: {case}: the line was read");
    }
}
