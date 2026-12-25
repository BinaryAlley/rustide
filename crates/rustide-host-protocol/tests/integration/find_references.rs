//! Tests for the messages that find references (FINDREF-024 to FINDREF-027 in specs/editor/find-all-references.md), as lines of JSON: what is written on the
//! wire is the contract with the language host, whatever the types on either side are called.

use rustide_host_protocol::{MessageToHost, ProtocolError, decode_message_from_host};
use serde_json::Value;

/// A well-formed batch with one definition and one place.
const FOUND_LINE: &str = concat!(
    r#"{"type":"referencesFoundNotification","body":{"requestId":7,"definitions":[{"number":0,"code":[{"text":"class","classification":"keyword"},"#,
    r#"{"text":" Shelf","classification":null}],"icon":"class","path":"C:/Sample/Shelf.cs","line":3,"column":14}],"places":[{"definition":0,"#,
    r#""project":"Sample","path":"C:/Sample/Use.cs","startLine":5,"startColumn":9,"endLine":5,"endColumn":14,"kind":"other","#,
    r#""code":[{"text":"Shelf","classification":"type.class"},{"text":" _first;","classification":null}],"codeStart":0,"codeEnd":5}]}}"#,
);

/// Where the definition of [`FOUND_LINE`] is declared.
const DECLARATION: &str = r#""path":"C:/Sample/Shelf.cs","line":3,"column":14"#;

/// Where the place of [`FOUND_LINE`] is in its file.
const RANGE: &str = r#""startLine":5,"startColumn":9,"endLine":5,"endColumn":14"#;

/// A well-formed answer of a search that found everything.
const COMPLETED_LINE: &str = r#"{"type":"findReferencesResponse","body":{"requestId":7,"outcome":{"kind":"completed","symbol":"Shelf","hasMore":false}}}"#;

/// A well-formed answer of a search that failed.
const FAILED_LINE: &str = r#"{"type":"findReferencesResponse","body":{"requestId":7,"outcome":{"kind":"failed","message":"no search"}}}"#;

/// A well-formed request.
const FIND_REQUEST: &str = r#"{"type":"findReferencesRequest","body":{"requestId":7,"path":"C:/Sample/Shelf.cs","version":4,"position":13}}"#;

/// A well-formed message that says that batches were taken.
const TAKEN_LINE: &str = r#"{"type":"referencesTakenNotification","body":{"requestId":7,"batchCount":2}}"#;

/// The names that the completion list has for kinds of symbols (FINDREF-025).
const ICONS: [&str; 17] = [
    "namespace",
    "class",
    "structure",
    "interface",
    "enum",
    "delegate",
    "constant",
    "field",
    "event",
    "property",
    "method",
    "extensionMethod",
    "localOrParameter",
    "keyword",
    "snippet",
    "enumMember",
    "other",
];

/// Checks that a message from the language host is read, and written again with the same fields and values.
#[expect(clippy::expect_used, reason = "the tests pass only lines of JSON that they wrote")]
fn assert_kept(case: &str, line: &str) {
    // Act
    let decoded = decode_message_from_host(line);

    // Assert
    let written = decoded.map_err(|error| error.to_string()).and_then(|message| serde_json::to_value(&message).map_err(|error| error.to_string()));
    let sent: Value = serde_json::from_str(line).expect("the line is JSON");
    assert_eq!(written, Ok(sent), "case: {case}");
}

/// Checks that `well_formed` is read, and that it is refused as a whole once its first `from` is `to`, so that nothing but the change can be what is refused.
fn assert_refused(case: &str, well_formed: &str, from: &str, to: &str) {
    // Arrange
    let line = well_formed.replacen(from, to, 1);

    // Act
    let unchanged = decode_message_from_host(well_formed);
    let result = decode_message_from_host(&line);

    // Assert
    assert_ne!(line, well_formed, "case: {case}: the line does not hold what the case changes");
    assert!(unchanged.is_ok(), "case: {case}: the line does not decode before it is changed: {:?}", unchanged.as_ref().map(|_| ()));
    assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {:?}", result.as_ref().map(|_| ()));
}

/// Covers FINDREF-025: a batch is read with everything it says. What makes no sense in it is for the frontend to leave out (FINDREF-028), not a broken message.
#[test]
fn decode_message_from_host_when_line_is_a_batch_of_references_should_keep_every_value() {
    let cases = [
        ("a definition and a place", FOUND_LINE.to_owned()),
        ("a symbol of a library", FOUND_LINE.replace(DECLARATION, r#""path":null,"line":null,"column":null"#)),
        ("nothing", r#"{"type":"referencesFoundNotification","body":{"requestId":18446744073709551615,"definitions":[],"places":[]}}"#.to_owned()),
        ("a definition that was not told", FOUND_LINE.replace(r#""definition":0"#, r#""definition":4294967295"#)),
        ("a place that ends before it starts", FOUND_LINE.replace(r#""endLine":5"#, r#""endLine":4"#)),
        ("a mark outside the code", FOUND_LINE.replace(r#""codeEnd":5"#, r#""codeEnd":4294967295"#)),
        ("the largest places", FOUND_LINE.replace(RANGE, r#""startLine":4294967295,"startColumn":4294967295,"endLine":4294967295,"endColumn":4294967295"#)),
        ("a code of other characters", FOUND_LINE.replace(" _first;", r"é𝄞\t\u0000")),
        ("a code of 1,000 characters", FOUND_LINE.replace(" _first;", &" ".repeat(995))),
    ];

    for (case, line) in cases {
        assert_kept(case, &line);
    }
}

/// Covers FINDREF-010 and FINDREF-025: every kind of use and every icon is read.
#[test]
fn decode_message_from_host_when_a_batch_names_kinds_should_know_each() {
    for kind in ["read", "write", "readWrite", "constructor", "name", "other"] {
        assert_kept(kind, &FOUND_LINE.replace(r#""kind":"other""#, &format!(r#""kind":"{kind}""#)));
    }
    for icon in ICONS {
        assert_kept(icon, &FOUND_LINE.replace(r#""icon":"class""#, &format!(r#""icon":"{icon}""#)));
    }
}

/// Covers FINDREF-025: a definition or a batch that is not one of this version is refused whole.
#[test]
fn decode_message_from_host_when_a_definition_is_malformed_should_return_invalid_message() {
    let deep_nesting = format!(r#""definitions":[{}{},{{"#, "[".repeat(1_000), "]".repeat(1_000));
    let two_messages = format!("}}]}}}}{FOUND_LINE}");
    let cases = [
        ("no request", r#""requestId":7,"#, ""),
        ("a request past 64 bits", r#""requestId":7"#, r#""requestId":18446744073709551616"#),
        ("no definitions", r#""definitions":["#, r#""headings":["#),
        ("no places", r#""places":["#, r#""locations":["#),
        ("a field the protocol does not define", r#""requestId":7"#, r#""requestId":7,"version":4"#),
        ("a type in other letters", "referencesFoundNotification", "ReferencesFoundNotification"),
        ("definitions nested 1,000 levels deep", r#""definitions":[{"#, &deep_nesting),
        ("two messages on one line", "}]}}", &two_messages),
        ("a truncated line", r#","codeEnd":5}]}}"#, r#","code"#),
        ("a definition that is null", r#""definitions":[{"#, r#""definitions":[null,{"#),
        ("a definition without its number", r#""number":0,"#, ""),
        ("a number that is negative", r#""number":0"#, r#""number":-1"#),
        ("a number past 32 bits", r#""number":0"#, r#""number":4294967296"#),
        ("a number that is null", r#""number":0"#, r#""number":null"#),
        ("a definition without its icon", r#""icon":"class","#, ""),
        ("an icon the protocol does not define", r#""icon":"class""#, r#""icon":"table""#),
        ("an icon in other letters", r#""icon":"class""#, r#""icon":"Class""#),
        ("a code that is text", r#"[{"text":"class","classification":"keyword"},{"text":" Shelf","classification":null}]"#, r#""class Shelf""#),
        ("a part without its text", r#""text":"class","#, ""),
        ("a part that says more", r#""text":"class""#, r#""text":"class","color":1"#),
        ("a part that is half a character", r#""text":"class""#, r#""text":"\uD834""#),
        ("a line that is negative", r#""line":3"#, r#""line":-3"#),
        ("a line that is not whole", r#""line":3"#, r#""line":3.5"#),
        ("a column past 32 bits", r#""column":14"#, r#""column":4294967296"#),
        ("a definition that says more", r#""number":0"#, r#""number":0,"project":"Sample""#),
        ("a definition with its number twice", r#""number":0"#, r#""number":0,"number":1"#),
    ];

    for (case, from, to) in cases {
        assert_refused(case, FOUND_LINE, from, to);
    }
}

/// Covers FINDREF-025: a batch with a place that is not one of this version is refused whole.
#[test]
fn decode_message_from_host_when_a_place_is_malformed_should_return_invalid_message() {
    let cases = [
        ("a place that is null", r#""places":[{"#, r#""places":[null,{"#),
        ("no definition", r#""definition":0,"#, ""),
        ("a definition that is null", r#""definition":0"#, r#""definition":null"#),
        ("a negative definition", r#""definition":0"#, r#""definition":-1"#),
        ("no project", r#""project":"Sample","#, ""),
        ("a project that is null", r#""project":"Sample""#, r#""project":null"#),
        ("no path", r#""path":"C:/Sample/Use.cs","#, ""),
        ("a path that is null", r#""path":"C:/Sample/Use.cs""#, r#""path":null"#),
        ("no start line", r#""startLine":5,"#, ""),
        ("no start column", r#""startColumn":9,"#, ""),
        ("no end line", r#""endLine":5,"#, ""),
        ("no end column", r#""endColumn":14,"#, ""),
        ("a negative start line", r#""startLine":5"#, r#""startLine":-5"#),
        ("an end column past 32 bits", r#""endColumn":14"#, r#""endColumn":4294967296"#),
        ("a start column that is text", r#""startColumn":9"#, r#""startColumn":"9""#),
        ("no kind", r#""kind":"other","#, ""),
        ("a kind that is null", r#""kind":"other""#, r#""kind":null"#),
        ("an empty kind", r#""kind":"other""#, r#""kind":"""#),
        ("a kind the protocol does not define", r#""kind":"other""#, r#""kind":"delete""#),
        ("a kind in other letters", r#""kind":"other""#, r#""kind":"readwrite""#),
        ("no code", r#""code":[{"text":"Shelf","classification":"type.class"},{"text":" _first;","classification":null}],"#, ""),
        ("no beginning of the mark", r#""codeStart":0,"#, ""),
        ("no end of the mark", r#","codeEnd":5"#, ""),
        ("a negative beginning of the mark", r#""codeStart":0"#, r#""codeStart":-1"#),
        ("a mark past 32 bits", r#""codeEnd":5"#, r#""codeEnd":4294967296"#),
        ("a place that says more", r#""codeEnd":5"#, r#""codeEnd":5,"containingType":"Use""#),
    ];

    for (case, from, to) in cases {
        assert_refused(case, FOUND_LINE, from, to);
    }
}

/// Covers FINDREF-027: every ending of a search is read.
#[test]
fn decode_message_from_host_when_line_is_a_find_references_response_should_keep_every_value() {
    let cases = [
        ("completed", COMPLETED_LINE.to_owned()),
        ("more than were told", COMPLETED_LINE.replace("false", "true")),
        ("no symbol", COMPLETED_LINE.replace("Shelf", "")),
        ("a symbol of other characters", COMPLETED_LINE.replace("Shelf", "é𝄞")),
        ("cancelled", r#"{"type":"findReferencesResponse","body":{"requestId":18446744073709551615,"outcome":{"kind":"cancelled"}}}"#.to_owned()),
        ("failed", FAILED_LINE.replace("no search", r"é𝄞\u0000")),
    ];

    for (case, line) in cases {
        assert_kept(case, &line);
    }
}

/// Covers FINDREF-027: an answer that is not one of this version is refused.
#[test]
fn decode_message_from_host_when_a_find_references_response_is_malformed_should_return_invalid_message() {
    let cases = [
        ("no request", COMPLETED_LINE, r#""requestId":7,"#, ""),
        ("no outcome", COMPLETED_LINE, r#","outcome":{"kind":"completed","symbol":"Shelf","hasMore":false}"#, ""),
        ("an outcome without its kind", COMPLETED_LINE, r#""kind":"completed","#, ""),
        ("an outcome in other letters", COMPLETED_LINE, r#""kind":"completed""#, r#""kind":"Completed""#),
        ("the outcome of formatting", COMPLETED_LINE, r#""kind":"completed""#, r#""kind":"formatted""#),
        ("no symbol", COMPLETED_LINE, r#""symbol":"Shelf","#, ""),
        ("a symbol that is null", COMPLETED_LINE, r#""symbol":"Shelf""#, r#""symbol":null"#),
        ("nothing about more places", COMPLETED_LINE, r#","hasMore":false"#, ""),
        ("a number for more places", COMPLETED_LINE, r#""hasMore":false"#, r#""hasMore":0"#),
        ("a completed outcome with places", COMPLETED_LINE, r#""kind":"completed""#, r#""kind":"completed","places":[]"#),
        ("a completed outcome with a message", COMPLETED_LINE, r#""kind":"completed""#, r#""kind":"completed","message":"m""#),
        ("a field the protocol does not define", COMPLETED_LINE, r#""requestId":7"#, r#""requestId":7,"version":4"#),
        ("a failure without its message", FAILED_LINE, r#","message":"no search""#, ""),
        ("a failure with a symbol", FAILED_LINE, r#""kind":"failed""#, r#""kind":"failed","symbol":"Shelf""#),
    ];

    for (case, well_formed, from, to) in cases {
        assert_refused(case, well_formed, from, to);
    }
}

/// Covers FINDREF-024 and FINDREF-026: what the frontend sends is read as it writes it.
#[test]
fn message_to_host_when_line_is_about_finding_references_should_keep_every_value() {
    // Arrange
    let cases = [
        ("a request", FIND_REQUEST.to_owned()),
        ("the largest request", FIND_REQUEST.replace(":7,", ":18446744073709551615,").replace(":4,", ":18446744073709551615,").replace(":13", ":4294967295")),
        ("a path of other characters", FIND_REQUEST.replace("Shelf", "é𝄞")),
        ("batches that were taken", TAKEN_LINE.to_owned()),
        ("the most batches", TAKEN_LINE.replace(r#""batchCount":2"#, r#""batchCount":4294967295"#)),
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

/// Covers FINDREF-024 and FINDREF-026: what leaves something out or says more than the protocol defines is not a message.
#[test]
fn message_to_host_when_a_message_about_finding_references_is_malformed_should_be_refused() {
    // Arrange
    let cases = [
        ("no request number", FIND_REQUEST, r#""requestId":7,"#, ""),
        ("no path", FIND_REQUEST, r#""path":"C:/Sample/Shelf.cs","#, ""),
        ("no version", FIND_REQUEST, r#""version":4,"#, ""),
        ("no position", FIND_REQUEST, r#","position":13"#, ""),
        ("a negative position", FIND_REQUEST, r#""position":13"#, r#""position":-13"#),
        ("a position past 32 bits", FIND_REQUEST, r#""position":13"#, r#""position":4294967296"#),
        ("the relation of another request", FIND_REQUEST, r#""position":13"#, r#""position":13,"relation":"definition""#),
        ("batches of no request", TAKEN_LINE, r#""requestId":7,"#, ""),
        ("no number of batches", TAKEN_LINE, r#","batchCount":2"#, ""),
        ("no batch", TAKEN_LINE, r#""batchCount":2"#, r#""batchCount":0"#),
        ("a negative number of batches", TAKEN_LINE, r#""batchCount":2"#, r#""batchCount":-2"#),
        ("batches past 32 bits", TAKEN_LINE, r#""batchCount":2"#, r#""batchCount":4294967296"#),
        ("batches that say more", TAKEN_LINE, r#""batchCount":2"#, r#""batchCount":2,"placeCount":3"#),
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
