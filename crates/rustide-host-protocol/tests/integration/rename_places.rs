//! Tests for the messages about what a rename would change (RENAME-026, RENAME-027 and RENAME-030 in specs/editor/rename.md), as lines of JSON: what is written
//! on the wire is the contract with the language host. The tests of the host have the same lines, in `MessageCodecRenamePlacesTests.cs`.

use rustide_host_protocol::{
    FilePlaces, MessageToHost, ProtocolError, RenameObstacle, RenameOverloads, RenamePlace, RenamePlaceKind, RenamePlacesOutcome, RenamePlacesRequest,
    RenamePlacesResponse, RenameTypeFile, RequestId, Utf16Offset, decode_message_from_host, encode_message_line,
};
use serde_json::Value;

/// A well-formed request for the places of a rename.
const PLACES_REQUEST: &str = concat!(
    r#"{"type":"renamePlacesRequest","body":{"requestId":7,"path":"C:/Sample/Basket.cs","version":4,"position":13,"#,
    r#""includeOverloads":false,"includeComments":true,"includeStrings":false}}"#,
);

/// The body of an answer with places of every kind in an open file and in a closed one.
const FOUND_BODY: &str = concat!(
    r#"{"requestId":7,"outcome":{"kind":"found","name":"Basket","start":13,"end":19,"overloads":"none","typeFile":"same","files":["#,
    r#"{"path":"C:/Sample/Basket.cs","version":4,"textHash":null,"places":[{"start":13,"end":19,"kind":"code"},{"start":30,"end":36,"kind":"comment"}]},"#,
    r#"{"path":"C:/Sample/é𝄞.cs","version":null,"textHash":"9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08","#,
    r#""places":[{"start":0,"end":4294967295,"kind":"string"}]}]}}"#,
);

/// Covers RENAME-026: the request is written with these names, in this order, each check box with its own value.
#[test]
fn encode_message_line_when_message_is_a_rename_places_request_should_produce_the_wire_format() {
    // Arrange
    let cases = [
        ("overloads", true, false, false, r#""includeOverloads":true,"includeComments":false,"includeStrings":false"#),
        ("comments", false, true, false, r#""includeOverloads":false,"includeComments":true,"includeStrings":false"#),
        ("strings", false, false, true, r#""includeOverloads":false,"includeComments":false,"includeStrings":true"#),
    ];

    for (case, include_overloads, include_comments, include_strings, written) in cases {
        let request = RenamePlacesRequest {
            request_id: RequestId::new(7),
            path: "C:/Sample/Basket.cs".to_owned(),
            version: 4,
            position: Utf16Offset::new(13),
            include_overloads,
            include_comments,
            include_strings,
        };

        // Act
        let line = encode_message_line(&MessageToHost::RenamePlacesRequest(request));

        // Assert
        let expected = PLACES_REQUEST.replace(r#""includeOverloads":false,"includeComments":true,"includeStrings":false"#, written);
        assert_eq!(line, Ok(format!("{expected}\n")), "case: {case}");
    }
}

/// Covers RENAME-026: the request is read as the frontend writes it.
#[test]
fn message_to_host_when_line_is_a_rename_places_request_should_keep_every_value() {
    // Arrange
    let largest = concat!(
        r#"{"type":"renamePlacesRequest","body":{"requestId":18446744073709551615,"path":"é𝄞","version":18446744073709551615,"position":4294967295,"#,
        r#""includeOverloads":true,"includeComments":true,"includeStrings":true}}"#,
    );
    let cases = [("one check box", PLACES_REQUEST), ("the largest values", largest)];

    for (case, line) in cases {
        // Act
        let decoded = serde_json::from_str::<MessageToHost>(line);

        // Assert
        let written = decoded.and_then(|message| serde_json::to_value(&message)).map_err(|error| error.to_string());
        let sent: Value = serde_json::from_str(line).expect("the line is JSON");
        assert_eq!(written, Ok(sent), "case: {case}");
    }
}

/// Covers RENAME-026: a request that leaves something out or says more than the protocol defines is not a request.
#[test]
fn message_to_host_when_a_rename_places_request_is_malformed_should_be_refused() {
    // Arrange
    let cases = [
        ("no request number", r#""requestId":7,"#, ""),
        ("no path", r#""path":"C:/Sample/Basket.cs","#, ""),
        ("a path that is null", r#""C:/Sample/Basket.cs""#, "null"),
        ("no version", r#""version":4,"#, ""),
        ("a version that is null", r#""version":4"#, r#""version":null"#),
        ("a negative version", r#""version":4"#, r#""version":-4"#),
        ("a version past 64 bits", r#""version":4"#, r#""version":18446744073709551616"#),
        ("no position", r#""position":13,"#, ""),
        ("a negative position", r#""position":13"#, r#""position":-13"#),
        ("a position past 32 bits", r#""position":13"#, r#""position":4294967296"#),
        ("a position that is not whole", r#""position":13"#, r#""position":13.5"#),
        ("nothing about overloads", r#""includeOverloads":false,"#, ""),
        ("nothing about comments", r#""includeComments":true,"#, ""),
        ("nothing about strings", r#","includeStrings":false"#, ""),
        ("overloads that are null", r#""includeOverloads":false"#, r#""includeOverloads":null"#),
        ("comments that are a number", r#""includeComments":true"#, r#""includeComments":1"#),
        ("strings that are text", r#""includeStrings":false"#, r#""includeStrings":"false""#),
        ("a new name, which the other request has", r#""position":13"#, r#""position":13,"newName":"Hamper""#),
        ("a field the protocol does not define", r#""position":13"#, r#""position":13,"renameFile":true"#),
        ("a type in other letters", "renamePlacesRequest", "RenamePlacesRequest"),
    ];

    for (case, from, to) in cases {
        let line = PLACES_REQUEST.replacen(from, to, 1);

        // Act
        let unchanged = serde_json::from_str::<MessageToHost>(PLACES_REQUEST);
        let result = serde_json::from_str::<MessageToHost>(&line);

        // Assert
        assert_ne!(line, PLACES_REQUEST, "case: {case}: the line does not hold what the case changes");
        assert!(unchanged.is_ok(), "case: {case}: the line is not read before it is changed: {:?}", unchanged.as_ref().map(|_| ()));
        assert!(result.is_err(), "case: {case}: the line was read");
    }
}

/// Covers RENAME-027 and RENAME-030: an answer with places in several files is written with these names, in this order.
#[test]
fn encode_message_line_when_a_rename_places_response_has_places_should_produce_the_wire_format() {
    // Arrange
    let open_file = FilePlaces {
        path: "C:/Sample/Basket.cs".to_owned(),
        version: Some(4),
        text_hash: None,
        places: vec![
            RenamePlace { start: Utf16Offset::new(13), end: Utf16Offset::new(19), kind: RenamePlaceKind::Code },
            RenamePlace { start: Utf16Offset::new(30), end: Utf16Offset::new(36), kind: RenamePlaceKind::Comment },
        ],
    };
    let closed_file = FilePlaces {
        path: "C:/Sample/é𝄞.cs".to_owned(),
        version: None,
        text_hash: Some("9f86d081884c7d659a2feaa0c55ad015a3bf4f1b2b0b822cd15d6c15b0f00a08".to_owned()),
        places: vec![RenamePlace { start: Utf16Offset::new(0), end: Utf16Offset::new(u32::MAX), kind: RenamePlaceKind::String }],
    };
    let outcome = RenamePlacesOutcome::Found {
        name: "Basket".to_owned(),
        start: Utf16Offset::new(13),
        end: Utf16Offset::new(19),
        overloads: RenameOverloads::None,
        type_file: Some(RenameTypeFile::Same),
        files: vec![open_file, closed_file],
    };
    let response = RenamePlacesResponse { request_id: RequestId::new(7), outcome };

    // Act
    let line = encode_message_line(&response);

    // Assert
    assert_eq!(line, Ok(format!("{FOUND_BODY}\n")));
}

/// Covers RENAME-027: every way in which overloads and the type's file are told is written with these names.
#[test]
fn encode_message_line_when_a_rename_places_response_tells_about_overloads_and_the_file_should_produce_the_wire_format() {
    // Arrange
    let cases = [
        ("neither", RenameOverloads::None, None, r#""overloads":"none","typeFile":null"#),
        ("overloads that may be included", RenameOverloads::Optional, None, r#""overloads":"optional","typeFile":null"#),
        ("overloads that always are", RenameOverloads::Always, None, r#""overloads":"always","typeFile":null"#),
        ("the file of the same name", RenameOverloads::None, Some(RenameTypeFile::Same), r#""overloads":"none","typeFile":"same""#),
        ("a file of another name", RenameOverloads::None, Some(RenameTypeFile::Different), r#""overloads":"none","typeFile":"different""#),
    ];

    for (case, overloads, type_file, written) in cases {
        let outcome = RenamePlacesOutcome::Found {
            name: "Add".to_owned(),
            start: Utf16Offset::new(3),
            end: Utf16Offset::new(6),
            overloads,
            type_file,
            files: Vec::new(),
        };
        let response = RenamePlacesResponse { request_id: RequestId::new(7), outcome };

        // Act
        let line = encode_message_line(&response);

        // Assert
        let expected = format!(r#"{{"requestId":7,"outcome":{{"kind":"found","name":"Add","start":3,"end":6,{written},"files":[]}}}}"#);
        assert_eq!(line, Ok(format!("{expected}\n")), "case: {case}");
    }
}

/// Covers RENAME-027: every other ending is written with these names, in this order. A reason without a name says so.
#[test]
fn encode_message_line_when_a_rename_places_response_has_no_places_should_produce_the_wire_format() {
    // Arrange
    let cases = [
        (
            "no name",
            RenamePlacesOutcome::NotRenamable { reason: RenameObstacle::NoName, name: None },
            r#"{"requestId":7,"outcome":{"kind":"notRenamable","reason":"noName","name":null}}"#,
        ),
        (
            "a library",
            RenamePlacesOutcome::NotRenamable { reason: RenameObstacle::Library, name: Some("Trim".to_owned()) },
            r#"{"requestId":7,"outcome":{"kind":"notRenamable","reason":"library","name":"Trim"}}"#,
        ),
        ("too many", RenamePlacesOutcome::TooMany {}, r#"{"requestId":7,"outcome":{"kind":"tooMany"}}"#),
        ("cancelled", RenamePlacesOutcome::Cancelled {}, r#"{"requestId":7,"outcome":{"kind":"cancelled"}}"#),
        ("failed", RenamePlacesOutcome::Failed { message: "é𝄞".to_owned() }, r#"{"requestId":7,"outcome":{"kind":"failed","message":"é𝄞"}}"#),
    ];

    for (case, outcome, body) in cases {
        let response = RenamePlacesResponse { request_id: RequestId::new(7), outcome };

        // Act
        let line = encode_message_line(&response);

        // Assert
        assert_eq!(line, Ok(format!("{body}\n")), "case: {case}");
    }
}

/// Covers RENAME-027: every ending is read, and written again with the same fields and values.
#[test]
fn decode_message_from_host_when_line_is_a_rename_places_response_should_keep_every_value() {
    // Arrange
    let cases = [
        ("places", FOUND_BODY.to_owned()),
        ("no type", FOUND_BODY.replace(r#""typeFile":"same""#, r#""typeFile":null"#)),
        ("a file of another name", FOUND_BODY.replace(r#""typeFile":"same""#, r#""typeFile":"different""#)),
        ("overloads that may be included", FOUND_BODY.replace(r#""overloads":"none""#, r#""overloads":"optional""#)),
        ("overloads that always are", FOUND_BODY.replace(r#""overloads":"none""#, r#""overloads":"always""#)),
        ("the largest version", FOUND_BODY.replace(r#""version":4"#, r#""version":18446744073709551615"#)),
        ("no name", r#"{"requestId":7,"outcome":{"kind":"notRenamable","reason":"noName","name":null}}"#.to_owned()),
        ("a library", r#"{"requestId":7,"outcome":{"kind":"notRenamable","reason":"library","name":"é𝄞"}}"#.to_owned()),
        ("too many", r#"{"requestId":7,"outcome":{"kind":"tooMany"}}"#.to_owned()),
        ("cancelled", r#"{"requestId":18446744073709551615,"outcome":{"kind":"cancelled"}}"#.to_owned()),
        ("failed", r#"{"requestId":7,"outcome":{"kind":"failed","message":"é𝄞\u0000"}}"#.to_owned()),
    ];

    for (case, body) in cases {
        let line = format!(r#"{{"type":"renamePlacesResponse","body":{body}}}"#);

        // Act
        let decoded = decode_message_from_host(&line);

        // Assert
        let written = decoded.map_err(|error| error.to_string()).and_then(|message| serde_json::to_value(&message).map_err(|error| error.to_string()));
        let sent: Value = serde_json::from_str(&line).expect("the line is JSON");
        assert_eq!(written, Ok(sent), "case: {case}");
    }
}

/// Covers RENAME-027: an answer whose places are not those of this version is refused whole. Each case is the well-formed line with one thing changed, so that
/// nothing but the change can be what is refused.
#[test]
fn decode_message_from_host_when_places_of_a_rename_are_malformed_should_return_invalid_message() {
    // Arrange
    let well_formed = format!(r#"{{"type":"renamePlacesResponse","body":{FOUND_BODY}}}"#);
    let cases = [
        ("no name", r#""name":"Basket","#, ""),
        ("a name that is null", r#""name":"Basket""#, r#""name":null"#),
        ("a name that is half a character", r#""name":"Basket""#, r#""name":"\uD834""#),
        ("no start", r#""start":13,"end":19,"overloads""#, r#""end":19,"overloads""#),
        ("no end", r#""end":19,"overloads""#, r#""overloads""#),
        ("a negative start", r#""start":13"#, r#""start":-13"#),
        ("an end past 32 bits", r#""end":19"#, r#""end":4294967296"#),
        ("nothing about overloads", r#""overloads":"none","#, ""),
        ("overloads that are null", r#""overloads":"none""#, r#""overloads":null"#),
        ("overloads that are a flag", r#""overloads":"none""#, r#""overloads":false"#),
        ("overloads the protocol does not define", r#""overloads":"none""#, r#""overloads":"some""#),
        ("overloads in other letters", r#""overloads":"none""#, r#""overloads":"None""#),
        ("nothing about the file of the type", r#""typeFile":"same","#, ""),
        ("a file of the type that the protocol does not define", r#""typeFile":"same""#, r#""typeFile":"partial""#),
        ("a file of the type in other letters", r#""typeFile":"same""#, r#""typeFile":"Same""#),
        ("no files", r#""files":["#, r#""documents":["#),
        ("a file that is null", r#""files":["#, r#""files":[null,"#),
        ("a file without its path", r#""path":"C:/Sample/Basket.cs","#, ""),
        ("a file that does not say that it has no version", r#""version":null,"#, ""),
        ("a file that does not say that it has no hash", r#""textHash":null,"#, ""),
        ("a negative version", r#""version":4"#, r#""version":-4"#),
        ("a hash that is a number", r#""textHash":null"#, r#""textHash":9"#),
        ("a file without its places", r#","places":[{"start":0,"end":4294967295,"kind":"string"}]"#, ""),
        ("places that are null", r#"[{"start":0,"end":4294967295,"kind":"string"}]"#, "null"),
        ("a file with edits, as the other answer has them", r#""textHash":null"#, r#""textHash":null,"edits":[]"#),
        ("a place that is null", r#""places":["#, r#""places":[null,"#),
        ("a place without its start", r#""start":30,"#, ""),
        ("a place without its end", r#""end":36,"#, ""),
        ("a place without its kind", r#","kind":"comment""#, ""),
        ("a place with an end past 32 bits", "4294967295", "4294967296"),
        ("a place of a kind that the protocol does not define", r#""kind":"code""#, r#""kind":"documentation""#),
        ("a place of a kind in other letters", r#""kind":"code""#, r#""kind":"Code""#),
        ("a place whose kind is null", r#""kind":"code""#, r#""kind":null"#),
        ("a place with a text", r#""start":30"#, r#""text":"Hamper","start":30"#),
        ("a field the protocol does not define", r#""kind":"found""#, r#""kind":"found","count":3"#),
    ];

    for (case, from, to) in cases {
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

/// Covers RENAME-027: an answer whose ending is not one of this version is refused whole, each case for the one thing that it changes.
#[test]
fn decode_message_from_host_when_a_rename_places_response_is_malformed_should_return_invalid_message() {
    // Arrange
    let no_name = r#"{"requestId":7,"outcome":{"kind":"notRenamable","reason":"noName","name":null}}"#;
    let too_many = r#"{"requestId":7,"outcome":{"kind":"tooMany"}}"#;
    let cancelled = r#"{"requestId":7,"outcome":{"kind":"cancelled"}}"#;
    let failed = r#"{"requestId":7,"outcome":{"kind":"failed","message":"m"}}"#;
    let cases = [
        ("no reason", no_name, r#""reason":"noName","#, ""),
        ("a reason that is null", no_name, r#""noName""#, "null"),
        ("a reason the protocol does not define", no_name, r#""noName""#, r#""keyword""#),
        ("a reason in other letters", no_name, r#""noName""#, r#""NoName""#),
        ("a reason that does not say that it has no name", no_name, r#","name":null"#, ""),
        ("a reason with a message", no_name, r#""name":null"#, r#""name":null,"message":"m""#),
        ("too many with a number", too_many, r#""kind":"tooMany""#, r#""kind":"tooMany","count":100001"#),
        ("cancelled with a message", cancelled, r#""kind":"cancelled""#, r#""kind":"cancelled","message":"m""#),
        ("a failure without its message", failed, r#","message":"m""#, ""),
        ("a failure whose message is null", failed, r#""message":"m""#, r#""message":null"#),
        ("an outcome of the other answer", cancelled, r#""kind":"cancelled""#, r#""kind":"invalidName""#),
        ("an outcome in other letters", cancelled, r#""kind":"cancelled""#, r#""kind":"Cancelled""#),
        ("an outcome without its kind", cancelled, r#""kind":"cancelled""#, ""),
        ("no request", cancelled, r#""requestId":7,"#, ""),
        ("a request past 64 bits", cancelled, r#""requestId":7"#, r#""requestId":18446744073709551616"#),
        ("a field the protocol does not define", cancelled, r#""requestId":7"#, r#""requestId":7,"version":4"#),
        ("a type in other letters", cancelled, "renamePlacesResponse", "RenamePlacesResponse"),
    ];

    for (case, body, from, to) in cases {
        let well_formed = format!(r#"{{"type":"renamePlacesResponse","body":{body}}}"#);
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

/// Covers RENAME-027, RENAME-030 and RENAME-033: an answer that breaks the rules about its values is still a message, because the frontend refuses it by
/// itself, which costs the rename and not the language host.
#[test]
fn decode_message_from_host_when_a_rename_places_response_breaks_the_rules_should_decode_all_of_it() {
    // Arrange
    let place = r#"{"start":13,"end":19,"kind":"code"}"#;
    let file = r#"{"path":"C:/Sample/Crate.cs","version":4,"textHash":null,"places":[]}"#;
    let cases = [
        ("more places", FOUND_BODY.replace(place, &vec![place; 100_001].join(","))),
        ("more files", FOUND_BODY.replacen(r#""files":["#, &format!(r#""files":[{},"#, vec![file; 9_999].join(",")), 1)),
        ("both a version and a hash", FOUND_BODY.replace(r#""version":null"#, r#""version":4"#)),
        ("neither a version nor a hash", FOUND_BODY.replace(r#""version":4"#, r#""version":null"#)),
        ("a hash of another form", FOUND_BODY.replace("9f86d081", "")),
        ("a place that ends before its start", FOUND_BODY.replace(r#""start":30,"end":36"#, r#""start":36,"end":30"#)),
        ("a library without a name", r#"{"requestId":7,"outcome":{"kind":"notRenamable","reason":"library","name":null}}"#.to_owned()),
    ];

    for (case, body) in cases {
        let line = format!(r#"{{"type":"renamePlacesResponse","body":{body}}}"#);

        // Act
        let decoded = decode_message_from_host(&line);

        // Assert
        let written = decoded.map_err(|error| error.to_string()).and_then(|message| serde_json::to_value(&message).map_err(|error| error.to_string()));
        let sent: Value = serde_json::from_str(&line).expect("the line is JSON");
        assert_ne!(body, FOUND_BODY, "case: {case}: the line does not hold what the case changes");
        assert!(written == Ok(sent), "case: {case}: the message is another one");
    }
}
