//! Tests for the messages about what a quick action changes (QUICKACT-025 in specs/editor/quick-actions.md), as lines of JSON: what is written on the wire is
//! the contract with the language host. The tests of the host have the same lines, in `MessageCodecQuickActionChangesTests.cs`.

use rustide_host_protocol::{
    DocumentChange, FileEdits, FixAllScope, MessageToHost, NewNamePlace, ProtocolError, QuickActionChangesOutcome, QuickActionChangesRequest,
    QuickActionChangesResponse, QuickActionListId, QuickActionNumber, QuickActionObstacle, RequestId, Utf16Offset, decode_message_from_host,
    encode_message_line,
};
use serde_json::Value;

/// A well-formed request for the changes of an action at its one place.
const CHANGES_REQUEST: &str =
    r#"{"type":"quickActionChangesRequest","body":{"requestId":7,"path":"C:/Sample/Shelf.cs","version":4,"list":5,"action":1,"fixAll":null}}"#;

/// The body of an answer that changes an open file and a closed one, with a warning and a new name.
const CHANGES_BODY: &str = concat!(
    r#"{"requestId":7,"outcome":{"kind":"changes","files":["#,
    r#"{"path":"C:/Sample/Shelf.cs","version":4,"textHash":null,"edits":[{"start":3,"end":5,"text":"\n    "},{"start":9,"end":4294967295,"text":""}]},"#,
    r#"{"path":"C:/Sample/é𝄞.cs","version":null,"textHash":"9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08","edits":[{"start":0,"end":0,"text":"é𝄞"}]}],"#,
    r#""warnings":["May change what the code means."],"newName":{"path":"C:/Sample/Shelf.cs","position":12}}}"#,
);

/// Covers QUICKACT-025: the request is written with these names, in this order, and says that it is about one place.
#[test]
fn encode_message_line_when_message_is_a_quick_action_changes_request_should_produce_the_wire_format() {
    // Arrange
    let cases = [
        ("one place", None, "null"),
        ("the document", Some(FixAllScope::Document), r#""document""#),
        ("the project", Some(FixAllScope::Project), r#""project""#),
        ("the solution", Some(FixAllScope::Solution), r#""solution""#),
        ("the member", Some(FixAllScope::ContainingMember), r#""containingMember""#),
        ("the type", Some(FixAllScope::ContainingType), r#""containingType""#),
    ];

    for (case, fix_all, written) in cases {
        let request = QuickActionChangesRequest {
            request_id: RequestId::new(7),
            path: "C:/Sample/Shelf.cs".to_owned(),
            version: 4,
            list: QuickActionListId::new(5),
            action: QuickActionNumber::new(1),
            fix_all,
        };

        // Act
        let line = encode_message_line(&MessageToHost::QuickActionChangesRequest(request));

        // Assert
        let expected = CHANGES_REQUEST.replace(r#""fixAll":null"#, &format!(r#""fixAll":{written}"#));
        assert_eq!(line, Ok(format!("{expected}\n")), "case: {case}");
    }
}

/// Covers QUICKACT-025: the request is read as the frontend writes it.
#[test]
fn message_to_host_when_line_is_a_quick_action_changes_request_should_keep_every_value() {
    // Arrange
    let largest = concat!(
        r#"{"type":"quickActionChangesRequest","body":{"requestId":18446744073709551615,"path":"é𝄞","version":18446744073709551615,"#,
        r#""list":18446744073709551615,"action":4294967295,"fixAll":"solution"}}"#,
    );
    let cases = [("one place", CHANGES_REQUEST), ("the largest values", largest)];

    for (case, line) in cases {
        // Act
        let decoded = serde_json::from_str::<MessageToHost>(line);

        // Assert
        let written = decoded.and_then(|message| serde_json::to_value(&message)).map_err(|error| error.to_string());
        let sent: Value = serde_json::from_str(line).expect("the line is JSON");
        assert_eq!(written, Ok(sent), "case: {case}");
    }
}

/// Covers QUICKACT-025: a request that leaves something out or says more than the protocol defines is not a request.
#[test]
fn message_to_host_when_a_quick_action_changes_request_is_malformed_should_be_refused() {
    // Arrange
    let cases = [
        ("no request number", r#""requestId":7,"#, ""),
        ("no path", r#""path":"C:/Sample/Shelf.cs","#, ""),
        ("a path that is null", r#""C:/Sample/Shelf.cs""#, "null"),
        ("no version", r#""version":4,"#, ""),
        ("a negative version", r#""version":4"#, r#""version":-4"#),
        ("no list", r#""list":5,"#, ""),
        ("a list that is null", r#""list":5"#, r#""list":null"#),
        ("a negative list", r#""list":5"#, r#""list":-5"#),
        ("a list past 64 bits", r#""list":5"#, r#""list":18446744073709551616"#),
        ("no action", r#""action":1,"#, ""),
        ("a negative action", r#""action":1"#, r#""action":-1"#),
        ("an action past 32 bits", r#""action":1"#, r#""action":4294967296"#),
        ("an action that is a title", r#""action":1"#, r#""action":"Add a type""#),
        ("nothing about other places", r#","fixAll":null"#, ""),
        ("a scope the protocol does not define", r#""fixAll":null"#, r#""fixAll":"file""#),
        ("a scope in other letters", r#""fixAll":null"#, r#""fixAll":"Document""#),
        ("a scope that is a flag", r#""fixAll":null"#, r#""fixAll":true"#),
        ("several scopes", r#""fixAll":null"#, r#""fixAll":["document"]"#),
        ("a field the protocol does not define", r#""action":1"#, r#""action":1,"title":"Add a type""#),
        ("a type in other letters", "quickActionChangesRequest", "QuickActionChangesRequest"),
    ];

    for (case, from, to) in cases {
        let line = CHANGES_REQUEST.replacen(from, to, 1);

        // Act
        let unchanged = serde_json::from_str::<MessageToHost>(CHANGES_REQUEST);
        let result = serde_json::from_str::<MessageToHost>(&line);

        // Assert
        assert_ne!(line, CHANGES_REQUEST, "case: {case}: the line does not hold what the case changes");
        assert!(unchanged.is_ok(), "case: {case}: the line is not read before it is changed: {:?}", unchanged.as_ref().map(|_| ()));
        assert!(result.is_err(), "case: {case}: the line was read");
    }
}

/// Covers QUICKACT-025, RENAME-029 and RENAME-030: every outcome and reason is written with these names, in this order. An edit is the change of a document
/// that other messages have too.
#[test]
fn encode_message_line_when_message_is_a_quick_action_changes_response_should_produce_the_wire_format() {
    // Arrange
    let open_file = FileEdits {
        path: "C:/Sample/Shelf.cs".to_owned(),
        version: Some(4),
        text_hash: None,
        edits: vec![
            DocumentChange { start: Utf16Offset::new(3), end: Utf16Offset::new(5), text: "\n    ".to_owned() },
            DocumentChange { start: Utf16Offset::new(9), end: Utf16Offset::new(u32::MAX), text: String::new() },
        ],
    };
    let closed_file = FileEdits {
        path: "C:/Sample/é𝄞.cs".to_owned(),
        version: None,
        text_hash: Some("9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08".to_owned()),
        edits: vec![DocumentChange { start: Utf16Offset::new(0), end: Utf16Offset::new(0), text: "é𝄞".to_owned() }],
    };
    let everything = QuickActionChangesOutcome::Changes {
        files: vec![open_file, closed_file],
        warnings: vec!["May change what the code means.".to_owned()],
        new_name: Some(NewNamePlace { path: "C:/Sample/Shelf.cs".to_owned(), position: Utf16Offset::new(12) }),
    };
    let nothing_else = QuickActionChangesOutcome::Changes { files: Vec::new(), warnings: Vec::new(), new_name: None };
    let cases = [
        ("changes", everything, CHANGES_BODY),
        ("changes with nothing else", nothing_else, r#"{"requestId":7,"outcome":{"kind":"changes","files":[],"warnings":[],"newName":null}}"#),
        ("nothing", QuickActionChangesOutcome::Nothing {}, r#"{"requestId":7,"outcome":{"kind":"nothing"}}"#),
        (
            "files",
            QuickActionChangesOutcome::NotPossible { reason: QuickActionObstacle::Files },
            r#"{"requestId":7,"outcome":{"kind":"notPossible","reason":"files"}}"#,
        ),
        (
            "a project",
            QuickActionChangesOutcome::NotPossible { reason: QuickActionObstacle::Project },
            r#"{"requestId":7,"outcome":{"kind":"notPossible","reason":"project"}}"#,
        ),
        (
            "something else",
            QuickActionChangesOutcome::NotPossible { reason: QuickActionObstacle::Other },
            r#"{"requestId":7,"outcome":{"kind":"notPossible","reason":"other"}}"#,
        ),
        (
            "too many",
            QuickActionChangesOutcome::NotPossible { reason: QuickActionObstacle::TooMany },
            r#"{"requestId":7,"outcome":{"kind":"notPossible","reason":"tooMany"}}"#,
        ),
        ("expired", QuickActionChangesOutcome::Expired {}, r#"{"requestId":7,"outcome":{"kind":"expired"}}"#),
        ("cancelled", QuickActionChangesOutcome::Cancelled {}, r#"{"requestId":7,"outcome":{"kind":"cancelled"}}"#),
        ("failed", QuickActionChangesOutcome::Failed { message: "é𝄞".to_owned() }, r#"{"requestId":7,"outcome":{"kind":"failed","message":"é𝄞"}}"#),
    ];

    for (case, outcome, body) in cases {
        let response = QuickActionChangesResponse { request_id: RequestId::new(7), outcome };

        // Act
        let line = encode_message_line(&response);

        // Assert
        assert_eq!(line, Ok(format!("{body}\n")), "case: {case}");
    }
}

/// Covers QUICKACT-025: every outcome and reason is read, and written again with the same fields and values.
#[test]
fn decode_message_from_host_when_line_is_a_quick_action_changes_response_should_keep_every_value() {
    // Arrange
    let cases = [
        ("changes", CHANGES_BODY.to_owned()),
        ("no new name", CHANGES_BODY.replace(r#"{"path":"C:/Sample/Shelf.cs","position":12}"#, "null")),
        ("no warnings", CHANGES_BODY.replace(r#""May change what the code means.""#, "")),
        (
            "the largest version and position",
            CHANGES_BODY.replace(r#""version":4"#, r#""version":18446744073709551615"#).replace(r#""position":12"#, r#""position":4294967295"#),
        ),
        ("nothing", r#"{"requestId":7,"outcome":{"kind":"nothing"}}"#.to_owned()),
        ("files", r#"{"requestId":7,"outcome":{"kind":"notPossible","reason":"files"}}"#.to_owned()),
        ("a project", r#"{"requestId":7,"outcome":{"kind":"notPossible","reason":"project"}}"#.to_owned()),
        ("something else", r#"{"requestId":7,"outcome":{"kind":"notPossible","reason":"other"}}"#.to_owned()),
        ("too many", r#"{"requestId":7,"outcome":{"kind":"notPossible","reason":"tooMany"}}"#.to_owned()),
        ("expired", r#"{"requestId":7,"outcome":{"kind":"expired"}}"#.to_owned()),
        ("cancelled", r#"{"requestId":18446744073709551615,"outcome":{"kind":"cancelled"}}"#.to_owned()),
        ("failed", r#"{"requestId":7,"outcome":{"kind":"failed","message":"é𝄞\u0000"}}"#.to_owned()),
    ];

    for (case, body) in cases {
        let line = format!(r#"{{"type":"quickActionChangesResponse","body":{body}}}"#);

        // Act
        let decoded = decode_message_from_host(&line);

        // Assert
        let written = decoded.map_err(|error| error.to_string()).and_then(|message| serde_json::to_value(&message).map_err(|error| error.to_string()));
        let sent: Value = serde_json::from_str(&line).expect("the line is JSON");
        assert_eq!(written, Ok(sent), "case: {case}");
    }
}

/// Covers QUICKACT-025: an answer that is not a message of this version is refused whole. Each case is a well-formed line with one thing changed, so that
/// nothing but the change can be what is refused.
#[test]
fn decode_message_from_host_when_a_quick_action_changes_response_is_malformed_should_return_invalid_message() {
    // Arrange
    let not_possible = r#"{"requestId":7,"outcome":{"kind":"notPossible","reason":"files"}}"#;
    let nothing = r#"{"requestId":7,"outcome":{"kind":"nothing"}}"#;
    let expired = r#"{"requestId":7,"outcome":{"kind":"expired"}}"#;
    let cancelled = r#"{"requestId":7,"outcome":{"kind":"cancelled"}}"#;
    let failed = r#"{"requestId":7,"outcome":{"kind":"failed","message":"m"}}"#;
    let cases = [
        ("a file without its path", CHANGES_BODY, r#""path":"C:/Sample/Shelf.cs","version""#, r#""version""#),
        ("a file that does not say that it has no version", CHANGES_BODY, r#""version":null,"#, ""),
        ("a file that does not say that it has no hash", CHANGES_BODY, r#""textHash":null,"#, ""),
        ("a file without its edits", CHANGES_BODY, r#","edits":[{"start":0,"end":0,"text":"é𝄞"}]"#, ""),
        ("a file with edits that are null", CHANGES_BODY, r#"[{"start":0,"end":0,"text":"é𝄞"}]"#, "null"),
        ("a file with places, as the answer about places has them", CHANGES_BODY, r#""textHash":null"#, r#""textHash":null,"places":[]"#),
        ("a file that is null", CHANGES_BODY, r#""files":["#, r#""files":[null,"#),
        ("a negative version", CHANGES_BODY, r#""version":4"#, r#""version":-4"#),
        ("a version past 64 bits", CHANGES_BODY, r#""version":4"#, r#""version":18446744073709551616"#),
        ("a hash that is a number", CHANGES_BODY, r#""textHash":null"#, r#""textHash":9"#),
        ("an edit without its start", CHANGES_BODY, r#""start":3,"#, ""),
        ("an edit without its end", CHANGES_BODY, r#""end":5,"#, ""),
        ("an edit without its text", CHANGES_BODY, r#","text":"\n    ""#, ""),
        ("an edit whose text is null", CHANGES_BODY, r#""text":"\n    ""#, r#""text":null"#),
        ("an edit with a kind", CHANGES_BODY, r#""start":3"#, r#""kind":"code","start":3"#),
        ("an edit with a negative start", CHANGES_BODY, r#""start":3"#, r#""start":-3"#),
        ("an edit with an end past 32 bits", CHANGES_BODY, "4294967295", "4294967296"),
        ("an outcome without its files", CHANGES_BODY, r#""files":["#, r#""documents":["#),
        ("an outcome without its warnings", CHANGES_BODY, r#""warnings":["May change what the code means."],"#, ""),
        ("warnings that are null", CHANGES_BODY, r#"["May change what the code means."]"#, "null"),
        ("a warning that is null", CHANGES_BODY, r#""warnings":["#, r#""warnings":[null,"#),
        ("a warning that is half a character", CHANGES_BODY, "May change what the code means.", r"\uD834"),
        ("an outcome that does not say that there is no new name", CHANGES_BODY, r#","newName":{"path":"C:/Sample/Shelf.cs","position":12}"#, ""),
        ("a new name without its path", CHANGES_BODY, r#"{"path":"C:/Sample/Shelf.cs","position":12}"#, r#"{"position":12}"#),
        ("a new name without its position", CHANGES_BODY, r#","position":12"#, ""),
        ("a new name with a negative position", CHANGES_BODY, r#""position":12"#, r#""position":-12"#),
        ("a new name with a position past 32 bits", CHANGES_BODY, r#""position":12"#, r#""position":4294967296"#),
        ("a new name with the name", CHANGES_BODY, r#""position":12"#, r#""position":12,"name":"shelf""#),
        ("changes with a field the protocol does not define", CHANGES_BODY, r#""kind":"changes""#, r#""kind":"changes","reason":"files""#),
        ("an outcome the protocol does not define", CHANGES_BODY, r#""kind":"changes""#, r#""kind":"renamed""#),
        ("no request", CHANGES_BODY, r#""requestId":7,"#, ""),
        ("a field the protocol does not define", CHANGES_BODY, r#""requestId":7"#, r#""requestId":7,"list":5"#),
        ("a reason the protocol does not define", not_possible, r#""files""#, r#""dialog""#),
        ("a reason in other letters", not_possible, r#""files""#, r#""Files""#),
        ("a reason that is null", not_possible, r#""files""#, "null"),
        ("no reason", not_possible, r#","reason":"files""#, ""),
        ("a reason with a message", not_possible, r#""reason":"files""#, r#""reason":"files","message":"m""#),
        ("nothing with a reason", nothing, r#""kind":"nothing""#, r#""kind":"nothing","reason":"files""#),
        ("expired with a list", expired, r#""kind":"expired""#, r#""kind":"expired","list":5"#),
        ("cancelled with a message", cancelled, r#""kind":"cancelled""#, r#""kind":"cancelled","message":"m""#),
        ("a failure without its message", failed, r#","message":"m""#, ""),
        ("a failure whose message is null", failed, r#""message":"m""#, r#""message":null"#),
    ];

    for (case, body, from, to) in cases {
        let well_formed = format!(r#"{{"type":"quickActionChangesResponse","body":{body}}}"#);
        let line = well_formed.replacen(from, to, 1);

        // Act
        let unchanged = decode_message_from_host(&well_formed);
        let result = decode_message_from_host(&line);

        // Assert
        assert_ne!(line, well_formed, "case: {case}: the line does not hold what the case changes");
        assert!(unchanged.is_ok(), "case: {case}: the line does not decode before it is changed: {:?}", unchanged.as_ref().map(|_| ()));
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {:?}", result.as_ref().map(|_| ()));
    }
}

/// Covers QUICKACT-025 and QUICKACT-028: an answer that breaks the limits of the protocol is still a message, because the frontend refuses it by itself, which
/// costs the action and not the language host.
#[test]
fn decode_message_from_host_when_a_quick_action_changes_response_is_past_the_limits_should_decode_all_of_it() {
    // Arrange
    let edit = r#"{"start":0,"end":0,"text":"é𝄞"}"#;
    let file = r#"{"path":"C:/Sample/Basket.cs","version":4,"textHash":null,"edits":[]}"#;
    let warning = r#""May change what the code means.""#;
    let cases = [
        ("one edit more", CHANGES_BODY.replace(edit, &vec![edit; 100_001].join(","))),
        ("one file more", CHANGES_BODY.replacen(r#""files":["#, &format!(r#""files":[{},"#, vec![file; 9_999].join(",")), 1)),
        ("one warning more", CHANGES_BODY.replace(warning, &vec![warning; 21].join(","))),
    ];

    for (case, body) in cases {
        let line = format!(r#"{{"type":"quickActionChangesResponse","body":{body}}}"#);

        // Act
        let decoded = decode_message_from_host(&line);

        // Assert
        let written = decoded.map_err(|error| error.to_string()).and_then(|message| serde_json::to_value(&message).map_err(|error| error.to_string()));
        let sent: Value = serde_json::from_str(&line).expect("the line is JSON");
        assert!(written == Ok(sent), "case: {case}: the message is another one");
    }
}
