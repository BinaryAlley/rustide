//! Tests for the messages that organize using directives (USINGS-040 to USINGS-042 in specs/editor/sort-usings.md), as lines of JSON: what is written on the
//! wire is the contract with the language host, whatever the types on either side are called.

use rustide_host_protocol::{MessageToHost, ProtocolError, decode_message_from_host};
use serde_json::Value;

/// A well-formed answer with one edit and two things left undone.
const ORGANIZED_LINE: &str = concat!(
    r#"{"type":"organizeUsingsResponse","body":{"requestId":7,"outcome":{"kind":"organized","edits":[{"start":3,"end":5,"text":"using A;\n"}],"#,
    r#""removedCount":2,"leftUndone":["errors","preprocessorDirectives"]}}}"#,
);

/// The one edit of [`ORGANIZED_LINE`].
const EDIT: &str = r#"{"start":3,"end":5,"text":"using A;\n"}"#;

/// What [`ORGANIZED_LINE`] left undone.
const LEFT_UNDONE: &str = r#"["errors","preprocessorDirectives"]"#;

/// A well-formed answer of a language host that could not read a directive.
const FAILED_LINE: &str = r#"{"type":"organizeUsingsResponse","body":{"requestId":7,"outcome":{"kind":"failed","message":"no semicolon"}}}"#;

/// A well-formed answer to a request that was cancelled.
const CANCELLED_LINE: &str = r#"{"type":"organizeUsingsResponse","body":{"requestId":7,"outcome":{"kind":"cancelled"}}}"#;

/// A well-formed request.
const REQUEST: &str = concat!(
    r#"{"type":"organizeUsingsRequest","body":{"requestId":7,"path":"C:/Sample/é𝄞.cs","version":4,"action":"removeAndSort","#,
    r#""systemFirst":true,"separateGroups":false}}"#,
);

/// Covers USINGS-041 and USINGS-042: every ending and every name is read, and written again with the same fields and values.
#[test]
fn decode_message_from_host_when_line_is_an_organize_usings_response_should_keep_every_value() {
    // Arrange
    let two = format!("{EDIT},{EDIT}");
    let cases = [
        ("an edit", ORGANIZED_LINE.to_owned()),
        ("two edits", ORGANIZED_LINE.replace(EDIT, &two)),
        ("no edits", ORGANIZED_LINE.replace(EDIT, "")),
        ("an edit that only deletes", ORGANIZED_LINE.replace(r"using A;\n", "")),
        ("the largest places", ORGANIZED_LINE.replace(r#""start":3,"end":5"#, r#""start":4294967295,"end":4294967295"#)),
        ("an edit that ends before it starts", ORGANIZED_LINE.replace(r#""end":5"#, r#""end":0"#)),
        ("a text of other characters", ORGANIZED_LINE.replace("using A;", r"é𝄞\r\t\u0000")),
        ("a text of a megabyte", ORGANIZED_LINE.replace("using A;", &"a".repeat(1_048_576))),
        ("none removed", ORGANIZED_LINE.replace(r#""removedCount":2"#, r#""removedCount":0"#)),
        ("the most removed", ORGANIZED_LINE.replace(r#""removedCount":2"#, r#""removedCount":4294967295"#)),
        ("nothing left undone", ORGANIZED_LINE.replace(LEFT_UNDONE, "[]")),
        ("no project", ORGANIZED_LINE.replace(LEFT_UNDONE, r#"["noProject"]"#)),
        ("missing references", ORGANIZED_LINE.replace(LEFT_UNDONE, r#"["missingReferences"]"#)),
        ("errors", ORGANIZED_LINE.replace(LEFT_UNDONE, r#"["errors"]"#)),
        ("other projects", ORGANIZED_LINE.replace(LEFT_UNDONE, r#"["otherProjects"]"#)),
        ("preprocessor directives", ORGANIZED_LINE.replace(LEFT_UNDONE, r#"["preprocessorDirectives"]"#)),
        ("cancelled", CANCELLED_LINE.replace(":7", ":18446744073709551615")),
        ("failed", FAILED_LINE.replace("no semicolon", r"é𝄞\u0000")),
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

/// Returns well-formed answers, each with one thing in them and what takes its place, after which the line is no message of this version. Nothing but the
/// change can be what is refused then.
fn malformed_answers() -> Vec<(&'static str, &'static str, &'static str, String)> {
    let deep_nesting = format!(r#""edits":[{}{},{{"#, "[".repeat(1_000), "]".repeat(1_000));
    let two_messages = format!("}}}}{ORGANIZED_LINE}");
    let of_edits = [
        ("an edit without its start", r#""start":3,"#, ""),
        ("an edit without its end", r#""end":5,"#, ""),
        ("an edit without its text", r#","text":"using A;\n""#, ""),
        ("an edit with a length", r#""end":5"#, r#""end":5,"length":2"#),
        ("an edit with its start twice", r#""start":3"#, r#""start":3,"start":4"#),
        ("a negative start", r#""start":3"#, r#""start":-3"#),
        ("a start that is text", r#""start":3"#, r#""start":"3""#),
        ("an end past 32 bits", r#""end":5"#, r#""end":4294967296"#),
        ("an end that is not whole", r#""end":5"#, r#""end":5.5"#),
        ("a text that is null", r#""text":"using A;\n""#, r#""text":null"#),
        ("a text that is half a character", "using A;", r"\uD834"),
        ("an edit that is null", r#""edits":[{"#, r#""edits":[null,{"#),
        ("edits nested 1,000 levels deep", r#""edits":[{"#, &deep_nesting),
    ];
    let of_outcomes = [
        ("no edits at all", r#""edits":["#, r#""ranges":["#),
        ("no number of the removed", r#""removedCount":2,"#, ""),
        ("a negative number of the removed", r#""removedCount":2"#, r#""removedCount":-2"#),
        ("a number of the removed past 32 bits", r#""removedCount":2"#, r#""removedCount":4294967296"#),
        ("a number of the removed that is null", r#""removedCount":2"#, r#""removedCount":null"#),
        ("a number of the removed that is text", r#""removedCount":2"#, r#""removedCount":"2""#),
        ("nothing about what is left undone", r#","leftUndone":["errors","preprocessorDirectives"]"#, ""),
        ("a null for what is left undone", LEFT_UNDONE, "null"),
        ("one name in place of a list", LEFT_UNDONE, r#""errors""#),
        ("a name that the protocol does not define", r#"["errors""#, r#"["warnings""#),
        ("a name in other letters", r#"["errors""#, r#"["Errors""#),
        ("an empty name", r#"["errors""#, r#"["""#),
        ("a name that is null", r#"["errors""#, "[null"),
        ("the outcome of formatting", r#""kind":"organized""#, r#""kind":"formatted""#),
        ("an outcome in other letters", r#""kind":"organized""#, r#""kind":"Organized""#),
        ("an outcome without its kind", r#""kind":"organized","#, ""),
        ("an organized outcome with a message", r#""kind":"organized""#, r#""kind":"organized","message":"m""#),
        ("no request", r#""requestId":7,"#, ""),
        ("a request past 64 bits", r#""requestId":7"#, r#""requestId":18446744073709551616"#),
        ("a field the protocol does not define", r#""requestId":7"#, r#""requestId":7,"version":4"#),
        ("a type in other letters", "organizeUsingsResponse", "OrganizeUsingsResponse"),
        ("the type of another answer", "organizeUsingsResponse", "formatResponse"),
        ("a truncated line", r#""preprocessorDirectives"]}}}"#, r#""prepro"#),
        ("two messages on one line", "}}}", &two_messages),
    ];
    let of_failures =
        [("a failure without its message", r#","message":"no semicolon""#, ""), ("a failure with edits", r#""failed""#, r#""failed","edits":[]"#)];
    let organized = of_edits.into_iter().chain(of_outcomes).map(|(case, from, to)| (case, ORGANIZED_LINE, from, to.to_owned()));
    let failed = of_failures.into_iter().map(|(case, from, to)| (case, FAILED_LINE, from, to.to_owned()));
    organized.chain(failed).collect()
}

/// Covers USINGS-041 and USINGS-042: an answer that is not a message of this version is refused whole.
#[test]
fn decode_message_from_host_when_an_organize_usings_response_is_malformed_should_return_invalid_message() {
    // Arrange
    let cases = malformed_answers();

    for (case, well_formed, from, to) in cases {
        let line = well_formed.replacen(from, &to, 1);

        // Act
        let unchanged = decode_message_from_host(well_formed);
        let result = decode_message_from_host(&line);

        // Assert
        assert_ne!(line, well_formed, "case: {case}: the line does not hold what the case changes");
        assert!(unchanged.is_ok(), "case: {case}: the line does not decode before it is changed: {:?}", unchanged.as_ref().map(|_| ()));
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {:?}", result.as_ref().map(|_| ()));
    }
}

/// Covers USINGS-041: a cancelled request comes with nothing else.
#[test]
fn decode_message_from_host_when_a_cancelled_organize_usings_response_says_more_should_return_invalid_message() {
    // Arrange
    let line = CANCELLED_LINE.replace(r#""kind":"cancelled""#, r#""kind":"cancelled","removedCount":0"#);

    // Act
    let result = decode_message_from_host(&line);

    // Assert
    assert_ne!(line, CANCELLED_LINE);
    assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "unexpected result: {:?}", result.as_ref().map(|_| ()));
}

/// Covers USINGS-040: the request is read as the frontend writes it, with each action and each choice.
#[test]
fn message_to_host_when_line_is_an_organize_usings_request_should_keep_every_value() {
    // Arrange
    let cases = [
        ("remove and sort", REQUEST.to_owned()),
        ("sort", REQUEST.replace("removeAndSort", "sort")),
        ("System among the others", REQUEST.replace(r#""systemFirst":true"#, r#""systemFirst":false"#)),
        ("separate groups", REQUEST.replace(r#""separateGroups":false"#, r#""separateGroups":true"#)),
        (
            "the largest numbers",
            REQUEST.replace(r#""requestId":7"#, r#""requestId":18446744073709551615"#).replace(r#""version":4"#, r#""version":18446744073709551615"#),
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

/// Covers USINGS-040: a request that leaves something out or says more than the protocol defines is not a request.
#[test]
fn message_to_host_when_an_organize_usings_request_is_malformed_should_be_refused() {
    // Arrange
    let cases = [
        ("no request number", r#""requestId":7,"#, ""),
        ("a negative request number", r#""requestId":7"#, r#""requestId":-7"#),
        ("no path", r#""path":"C:/Sample/é𝄞.cs","#, ""),
        ("a path that is null", r#""C:/Sample/é𝄞.cs""#, "null"),
        ("no version", r#""version":4,"#, ""),
        ("a version that is text", r#""version":4"#, r#""version":"4""#),
        ("no action", r#""action":"removeAndSort","#, ""),
        ("an action that is null", r#""removeAndSort""#, "null"),
        ("an action the protocol does not define", "removeAndSort", "remove"),
        ("an action in other letters", "removeAndSort", "RemoveAndSort"),
        ("an empty action", "removeAndSort", ""),
        ("nothing about System", r#""systemFirst":true,"#, ""),
        ("a number for System", r#""systemFirst":true"#, r#""systemFirst":1"#),
        ("a null for System", r#""systemFirst":true"#, r#""systemFirst":null"#),
        ("nothing about groups", r#","separateGroups":false"#, ""),
        ("a text for groups", r#""separateGroups":false"#, r#""separateGroups":"false""#),
        ("a field the protocol does not define", r#""requestId":7"#, r#""requestId":7,"scope":{"kind":"document"}"#),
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
