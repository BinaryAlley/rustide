//! Tests for the messages about the edits of a rename (RENAME-028 to RENAME-030 in specs/editor/rename.md), as lines of JSON: what is written on the wire is
//! the contract with the language host. The tests of the host have the same lines, in `MessageCodecRenameTests.cs`.

use rustide_host_protocol::{
    DocumentChange, FileEdits, MessageToHost, ProtocolError, RenameConflict, RenameObstacle, RenameOutcome, RenameRequest, RenameResponse, RequestId,
    Utf16Offset, decode_message_from_host, encode_message_line,
};
use serde_json::Value;

/// A well-formed request for the edits of a rename.
const RENAME_REQUEST: &str = concat!(
    r#"{"type":"renameRequest","body":{"requestId":7,"path":"C:/Sample/Basket.cs","version":4,"position":13,"#,
    r#""includeOverloads":false,"includeComments":true,"includeStrings":false,"newName":"Hamper"}}"#,
);

/// The body of an answer with edits in an open file and in a closed one, and with a conflict.
const RENAMED_BODY: &str = concat!(
    r#"{"requestId":7,"outcome":{"kind":"renamed","files":["#,
    r#"{"path":"C:/Sample/Basket.cs","version":4,"textHash":null,"edits":[{"start":13,"end":19,"text":"Hamper"},{"start":30,"end":4294967295,"text":""}]},"#,
    r#"{"path":"C:/Sample/é𝄞.cs","version":null,"textHash":"9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08","edits":[{"start":0,"end":0,"text":"this."}]}],"#,
    r#""conflicts":[{"path":"C:/Sample/Hamper.cs","start":21,"end":27}],"hasMoreConflicts":true}}"#,
);

/// Covers RENAME-028: the request is written with these names, in this order.
#[test]
fn encode_message_line_when_message_is_a_rename_request_should_produce_the_wire_format() {
    // Arrange
    let request = RenameRequest {
        request_id: RequestId::new(7),
        path: "C:/Sample/Basket.cs".to_owned(),
        version: 4,
        position: Utf16Offset::new(13),
        include_overloads: false,
        include_comments: true,
        include_strings: false,
        new_name: "Hamper".to_owned(),
    };

    // Act
    let line = encode_message_line(&MessageToHost::RenameRequest(request));

    // Assert
    assert_eq!(line, Ok(format!("{RENAME_REQUEST}\n")));
}

/// Covers RENAME-028: the request is read as the frontend writes it. What the new name may be is for the host to answer.
#[test]
fn message_to_host_when_line_is_a_rename_request_should_keep_every_value() {
    // Arrange
    let largest = concat!(
        r#"{"type":"renameRequest","body":{"requestId":18446744073709551615,"path":"é𝄞","version":18446744073709551615,"position":4294967295,"#,
        r#""includeOverloads":true,"includeComments":true,"includeStrings":true,"newName":"é𝄞"}}"#,
    );
    let cases = [
        ("a name", RENAME_REQUEST.to_owned()),
        ("the largest values", largest.to_owned()),
        ("an empty name", RENAME_REQUEST.replace("Hamper", "")),
        ("a name of more than 512 units", RENAME_REQUEST.replace("Hamper", &"a".repeat(513))),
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

/// Covers RENAME-028: a request that leaves something out or says more than the protocol defines is not a request.
#[test]
fn message_to_host_when_a_rename_request_is_malformed_should_be_refused() {
    // Arrange
    let cases = [
        ("no request number", r#""requestId":7,"#, ""),
        ("no path", r#""path":"C:/Sample/Basket.cs","#, ""),
        ("no version", r#""version":4,"#, ""),
        ("a negative version", r#""version":4"#, r#""version":-4"#),
        ("no position", r#""position":13,"#, ""),
        ("a position past 32 bits", r#""position":13"#, r#""position":4294967296"#),
        ("nothing about overloads", r#""includeOverloads":false,"#, ""),
        ("nothing about comments", r#""includeComments":true,"#, ""),
        ("nothing about strings", r#""includeStrings":false,"#, ""),
        ("strings that are null", r#""includeStrings":false"#, r#""includeStrings":null"#),
        ("no new name", r#","newName":"Hamper""#, ""),
        ("a new name that is null", r#""Hamper""#, "null"),
        ("a new name that is a number", r#""Hamper""#, "1"),
        ("a new name that is half a character", "Hamper", r"\uD834"),
        ("a field the protocol does not define", r#""newName":"Hamper""#, r#""newName":"Hamper","renameFile":true"#),
        ("a type in other letters", "renameRequest", "RenameRequest"),
    ];

    for (case, from, to) in cases {
        let line = RENAME_REQUEST.replacen(from, to, 1);

        // Act
        let unchanged = serde_json::from_str::<MessageToHost>(RENAME_REQUEST);
        let result = serde_json::from_str::<MessageToHost>(&line);

        // Assert
        assert_ne!(line, RENAME_REQUEST, "case: {case}: the line does not hold what the case changes");
        assert!(unchanged.is_ok(), "case: {case}: the line is not read before it is changed: {:?}", unchanged.as_ref().map(|_| ()));
        assert!(result.is_err(), "case: {case}: the line was read");
    }
}

/// Covers RENAME-029 and RENAME-030: every ending is written with these names, in this order.
#[test]
fn encode_message_line_when_message_is_a_rename_response_should_produce_the_wire_format() {
    // Arrange
    let open_file = FileEdits {
        path: "C:/Sample/Basket.cs".to_owned(),
        version: Some(4),
        text_hash: None,
        edits: vec![
            DocumentChange { start: Utf16Offset::new(13), end: Utf16Offset::new(19), text: "Hamper".to_owned() },
            DocumentChange { start: Utf16Offset::new(30), end: Utf16Offset::new(u32::MAX), text: String::new() },
        ],
    };
    let closed_file = FileEdits {
        path: "C:/Sample/é𝄞.cs".to_owned(),
        version: None,
        text_hash: Some("9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08".to_owned()),
        edits: vec![DocumentChange { start: Utf16Offset::new(0), end: Utf16Offset::new(0), text: "this.".to_owned() }],
    };
    let conflict = RenameConflict { path: "C:/Sample/Hamper.cs".to_owned(), start: Utf16Offset::new(21), end: Utf16Offset::new(27) };
    let everything = RenameOutcome::Renamed { files: vec![open_file, closed_file], conflicts: vec![conflict], has_more_conflicts: true };
    let nothing = RenameOutcome::Renamed { files: Vec::new(), conflicts: Vec::new(), has_more_conflicts: false };
    let cases = [
        ("edits and a conflict", everything, RENAMED_BODY),
        ("no edits", nothing, r#"{"requestId":7,"outcome":{"kind":"renamed","files":[],"conflicts":[],"hasMoreConflicts":false}}"#),
        ("a name that cannot be one", RenameOutcome::InvalidName {}, r#"{"requestId":7,"outcome":{"kind":"invalidName"}}"#),
        (
            "no name",
            RenameOutcome::NotRenamable { reason: RenameObstacle::NoName, name: None },
            r#"{"requestId":7,"outcome":{"kind":"notRenamable","reason":"noName","name":null}}"#,
        ),
        (
            "a library",
            RenameOutcome::NotRenamable { reason: RenameObstacle::Library, name: Some("Trim".to_owned()) },
            r#"{"requestId":7,"outcome":{"kind":"notRenamable","reason":"library","name":"Trim"}}"#,
        ),
        ("too many", RenameOutcome::TooMany {}, r#"{"requestId":7,"outcome":{"kind":"tooMany"}}"#),
        ("cancelled", RenameOutcome::Cancelled {}, r#"{"requestId":7,"outcome":{"kind":"cancelled"}}"#),
        ("failed", RenameOutcome::Failed { message: "é𝄞".to_owned() }, r#"{"requestId":7,"outcome":{"kind":"failed","message":"é𝄞"}}"#),
    ];

    for (case, outcome, body) in cases {
        let response = RenameResponse { request_id: RequestId::new(7), outcome };

        // Act
        let line = encode_message_line(&response);

        // Assert
        assert_eq!(line, Ok(format!("{body}\n")), "case: {case}");
    }
}

/// Covers RENAME-029: every ending is read, and written again with the same fields and values.
#[test]
fn decode_message_from_host_when_line_is_a_rename_response_should_keep_every_value() {
    // Arrange
    let cases = [
        ("edits and a conflict", RENAMED_BODY.to_owned()),
        (
            "no conflicts",
            RENAMED_BODY.replace(r#"[{"path":"C:/Sample/Hamper.cs","start":21,"end":27}],"hasMoreConflicts":true"#, r#"[],"hasMoreConflicts":false"#),
        ),
        (
            "the largest version and place",
            RENAMED_BODY.replace(r#""version":4"#, r#""version":18446744073709551615"#).replace(r#""end":27"#, r#""end":4294967295"#),
        ),
        ("a name that cannot be one", r#"{"requestId":7,"outcome":{"kind":"invalidName"}}"#.to_owned()),
        ("no name", r#"{"requestId":7,"outcome":{"kind":"notRenamable","reason":"noName","name":null}}"#.to_owned()),
        ("a library", r#"{"requestId":7,"outcome":{"kind":"notRenamable","reason":"library","name":"Trim"}}"#.to_owned()),
        ("too many", r#"{"requestId":7,"outcome":{"kind":"tooMany"}}"#.to_owned()),
        ("cancelled", r#"{"requestId":18446744073709551615,"outcome":{"kind":"cancelled"}}"#.to_owned()),
        ("failed", r#"{"requestId":7,"outcome":{"kind":"failed","message":"é𝄞\u0000"}}"#.to_owned()),
    ];

    for (case, body) in cases {
        let line = format!(r#"{{"type":"renameResponse","body":{body}}}"#);

        // Act
        let decoded = decode_message_from_host(&line);

        // Assert
        let written = decoded.map_err(|error| error.to_string()).and_then(|message| serde_json::to_value(&message).map_err(|error| error.to_string()));
        let sent: Value = serde_json::from_str(&line).expect("the line is JSON");
        assert_eq!(written, Ok(sent), "case: {case}");
    }
}

/// Covers RENAME-029: an answer that is not a message of this version is refused whole. Each case is a well-formed line with one thing changed, so that nothing
/// but the change can be what is refused.
#[test]
fn decode_message_from_host_when_a_rename_response_is_malformed_should_return_invalid_message() {
    // Arrange
    let invalid_name = r#"{"requestId":7,"outcome":{"kind":"invalidName"}}"#;
    let library = r#"{"requestId":7,"outcome":{"kind":"notRenamable","reason":"library","name":"Trim"}}"#;
    let too_many = r#"{"requestId":7,"outcome":{"kind":"tooMany"}}"#;
    let cancelled = r#"{"requestId":7,"outcome":{"kind":"cancelled"}}"#;
    let failed = r#"{"requestId":7,"outcome":{"kind":"failed","message":"m"}}"#;
    let cases = [
        ("no files", RENAMED_BODY, r#""files":["#, r#""documents":["#),
        ("a file that is null", RENAMED_BODY, r#""files":["#, r#""files":[null,"#),
        ("a file without its edits", RENAMED_BODY, r#","edits":[{"start":0,"end":0,"text":"this."}]"#, ""),
        ("a file with places, as the other answer has them", RENAMED_BODY, r#""textHash":null"#, r#""textHash":null,"places":[]"#),
        ("a file that does not say that it has no version", RENAMED_BODY, r#""version":null,"#, ""),
        ("a file that does not say that it has no hash", RENAMED_BODY, r#""textHash":null,"#, ""),
        ("an edit without its text", RENAMED_BODY, r#","text":"Hamper""#, ""),
        ("an edit with a kind, as a place has it", RENAMED_BODY, r#""text":"Hamper""#, r#""text":"Hamper","kind":"code""#),
        ("no conflicts", RENAMED_BODY, r#""conflicts":[{"path":"C:/Sample/Hamper.cs","start":21,"end":27}],"#, ""),
        ("conflicts that are null", RENAMED_BODY, r#"[{"path":"C:/Sample/Hamper.cs","start":21,"end":27}]"#, "null"),
        ("a conflict that is null", RENAMED_BODY, r#""conflicts":["#, r#""conflicts":[null,"#),
        ("a conflict without its path", RENAMED_BODY, r#""path":"C:/Sample/Hamper.cs","#, ""),
        ("a conflict without its start", RENAMED_BODY, r#""start":21,"#, ""),
        ("a conflict without its end", RENAMED_BODY, r#","end":27"#, ""),
        ("a conflict with a negative start", RENAMED_BODY, r#""start":21"#, r#""start":-21"#),
        ("a conflict with an end past 32 bits", RENAMED_BODY, r#""end":27"#, r#""end":4294967296"#),
        ("a conflict with a message", RENAMED_BODY, r#""end":27"#, r#""end":27,"message":"m""#),
        ("nothing about more conflicts", RENAMED_BODY, r#","hasMoreConflicts":true"#, ""),
        ("more conflicts that are a number", RENAMED_BODY, r#""hasMoreConflicts":true"#, r#""hasMoreConflicts":3"#),
        ("more conflicts that are null", RENAMED_BODY, r#""hasMoreConflicts":true"#, r#""hasMoreConflicts":null"#),
        ("edits with a field the protocol does not define", RENAMED_BODY, r#""kind":"renamed""#, r#""kind":"renamed","warnings":[]"#),
        ("an outcome of the other answer", RENAMED_BODY, r#""kind":"renamed""#, r#""kind":"found""#),
        ("no request", RENAMED_BODY, r#""requestId":7,"#, ""),
        ("a field beside the outcome", RENAMED_BODY, r#""requestId":7"#, r#""requestId":7,"newName":"Hamper""#),
        ("a type in other letters", RENAMED_BODY, "renameResponse", "RenameResponse"),
        ("an invalid name with the name", invalid_name, r#""kind":"invalidName""#, r#""kind":"invalidName","name":"1a""#),
        ("a library that says nothing about a name", library, r#","name":"Trim""#, ""),
        ("a reason the protocol does not define", library, r#""library""#, r#""metadata""#),
        ("too many with a number", too_many, r#""kind":"tooMany""#, r#""kind":"tooMany","count":100001"#),
        ("cancelled with a message", cancelled, r#""kind":"cancelled""#, r#""kind":"cancelled","message":"m""#),
        ("a failure without its message", failed, r#","message":"m""#, ""),
    ];

    for (case, body, from, to) in cases {
        let well_formed = format!(r#"{{"type":"renameResponse","body":{body}}}"#);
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

/// Covers RENAME-029, RENAME-030 and RENAME-033: an answer that breaks the rules about its values is still a message, because the frontend refuses it by
/// itself, which costs the rename and not the language host.
#[test]
fn decode_message_from_host_when_a_rename_response_breaks_the_rules_should_decode_all_of_it() {
    // Arrange
    let edit = r#"{"start":0,"end":0,"text":"this."}"#;
    let conflict = r#"{"path":"C:/Sample/Hamper.cs","start":21,"end":27}"#;
    let cases = [
        ("more edits", RENAMED_BODY.replace(edit, &vec![edit; 100_001].join(","))),
        ("more conflicts", RENAMED_BODY.replace(conflict, &vec![conflict; 1_001].join(","))),
        ("both a version and a hash", RENAMED_BODY.replace(r#""version":null"#, r#""version":4"#)),
        ("neither a version nor a hash", RENAMED_BODY.replace(r#""version":4"#, r#""version":null"#)),
        ("a conflict that ends before its start", RENAMED_BODY.replace(r#""start":21,"end":27"#, r#""start":27,"end":21"#)),
    ];

    for (case, body) in cases {
        let line = format!(r#"{{"type":"renameResponse","body":{body}}}"#);

        // Act
        let decoded = decode_message_from_host(&line);

        // Assert
        let written = decoded.map_err(|error| error.to_string()).and_then(|message| serde_json::to_value(&message).map_err(|error| error.to_string()));
        let sent: Value = serde_json::from_str(&line).expect("the line is JSON");
        assert_ne!(body, RENAMED_BODY, "case: {case}: the line does not hold what the case changes");
        assert!(written == Ok(sent), "case: {case}: the message is another one");
    }
}
