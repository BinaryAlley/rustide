//! Hostile-input tests for [`rustide_host_protocol::decode_message_from_host`]: lines that no well-behaved host writes.

use rustide_host_protocol::{CompletionOutcome, MessageFromHost, ProtocolError, SymbolLocationOutcome, decode_message_from_host};

#[test]
fn decode_message_from_host_when_line_is_malformed_should_return_invalid_message() {
    // Arrange
    let one_megabyte_string = format!(r#"{{"type":"hostReadyNotification","body":{{"protocolVersion":"{}"}}}}"#, "a".repeat(1_048_576));
    let deep_nesting = format!("{}{}", "[".repeat(1_000), "]".repeat(1_000));
    let cases = [
        ("truncated", r#"{"type":"hostReadyNotification","body":{"protocolVer"#.to_owned()),
        ("wrong type", r#"{"type":"hostReadyNotification","body":{"protocolVersion":"one"}}"#.to_owned()),
        ("missing field", r#"{"type":"projectEvaluatedNotification","body":{"requestId":1}}"#.to_owned()),
        ("duplicate key", r#"{"type":"hostReadyNotification","body":{"protocolVersion":1,"protocolVersion":2}}"#.to_owned()),
        ("negative number", r#"{"type":"hostReadyNotification","body":{"protocolVersion":-1}}"#.to_owned()),
        ("NUL character", "\0".to_owned()),
        ("byte-order mark", "\u{FEFF}{}".to_owned()),
        ("1 MB value of the wrong type", one_megabyte_string),
        ("1,000 levels of nesting", deep_nesting),
    ];

    for (case, line) in cases {
        // Act
        let result = decode_message_from_host(&line);

        // Assert
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {:?}", result.as_ref().map(|_| ()));
    }
}

#[test]
fn decode_message_from_host_when_completion_answer_is_malformed_should_return_invalid_message() {
    // Arrange
    let entry_with = |id: &str, kind: &str, insertion_text: &str| {
        format!(
            concat!(
                r#"{{"type":"completionResponse","body":{{"requestId":1,"outcome":{{"kind":"completed","start":0,"end":0,"entries":[{{"id":{},"#,
                r#""displayText":"a","displaySuffix":"","secondaryText":"","filterText":"a","sortText":"a","kind":{},"accessibility":"public","#,
                r#""isFromUnimportedNamespace":false,"isPreselected":false,"insertionText":{}}}],"isSuggestionModeRequired":false}}}}}}"#,
            ),
            id, kind, insertion_text
        )
    };
    let cases = [
        ("a negative entry id", entry_with("-1", r#""field""#, "null")),
        ("an entry id past 32 bits", entry_with("4294967296", r#""field""#, "null")),
        ("an entry kind that is a number", entry_with("1", "3", "null")),
        ("an entry kind the protocol does not define", entry_with("1", r#""operator""#, "null")),
        ("an insertion text that is a number", entry_with("1", r#""field""#, "7")),
        ("a negative span start", r#"{"type":"completionResponse","body":{"requestId":1,"outcome":{"kind":"completed","start":-1,"end":0,"entries":[],"isSuggestionModeRequired":false}}}"#.to_owned()),
        ("a span end past 32 bits", r#"{"type":"completionResponse","body":{"requestId":1,"outcome":{"kind":"completed","start":0,"end":4294967296,"entries":[],"isSuggestionModeRequired":false}}}"#.to_owned()),
        ("entries that are not a list", r#"{"type":"completionResponse","body":{"requestId":1,"outcome":{"kind":"completed","start":0,"end":0,"entries":{},"isSuggestionModeRequired":false}}}"#.to_owned()),
        ("a description part classified by a number", r#"{"type":"completionDescriptionResponse","body":{"requestId":1,"outcome":{"kind":"described","parts":[{"text":"a","classification":1}]}}}"#.to_owned()),
        ("a negative commit caret", r#"{"type":"completionCommitResponse","body":{"requestId":1,"outcome":{"kind":"committed","edits":[],"caret":-1}}}"#.to_owned()),
        ("a commit edit without its text", r#"{"type":"completionCommitResponse","body":{"requestId":1,"outcome":{"kind":"committed","edits":[{"start":0,"end":0}],"caret":null}}}"#.to_owned()),
        ("a truncated completion response", r#"{"type":"completionResponse","body":{"requestId":1,"outcome":{"kind":"completed","start":0,"end":0,"entries":[{"id":1,"displ"#.to_owned()),
    ];

    for (case, line) in cases {
        // Act
        let result = decode_message_from_host(&line);

        // Assert
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {:?}", result.as_ref().map(|_| ()));
    }
}

/// Covers GODEF-010, GODEF-012 and GODEF-015.
#[test]
fn decode_message_from_host_when_a_symbol_location_answer_is_malformed_should_return_invalid_message() {
    // Arrange
    let cases = [
        (
            "a negative line",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":-1,"startColumn":1,"endLine":1,"endColumn":1,"code":[]}]}}}"#,
        ),
        (
            "a line past 32 bits",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":4294967296,"code":[]}]}}}"#,
        ),
        (
            "a location without a path",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[]}]}}}"#,
        ),
        (
            "a location without a code",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1}]}}}"#,
        ),
        ("a completed outcome without a symbol", r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","locations":[]}}}"#),
        (
            "an unknown relation in a request",
            r#"{"type":"symbolLocationRequest","body":{"requestId":1,"path":"a","version":1,"position":0,"relation":"resolve"}}"#,
        ),
        (
            "a location list that is not a list",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":{}}}}"#,
        ),
        (
            "a truncated location answer",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","sta"#,
        ),
    ];

    for (case, line) in cases {
        // Act
        let result = decode_message_from_host(line);

        // Assert
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {:?}", result.as_ref().map(|_| ()));
    }
}

/// Covers GODEF-015.
#[test]
fn decode_message_from_host_when_the_code_of_a_symbol_location_is_malformed_should_return_invalid_message() {
    // Arrange
    let cases = [
        (
            "a code that is a string, as in version 13",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":"class Shelf"}]}}}"#,
        ),
        (
            "a code that is null",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":null}]}}}"#,
        ),
        (
            "a part that is a string",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":["class Shelf"]}]}}}"#,
        ),
        (
            "a part without any field",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[{}]}]}}}"#,
        ),
        (
            "a part without its text",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[{"classification":"keyword"}]}]}}}"#,
        ),
        (
            "a part without its classification",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[{"text":"class"}]}]}}}"#,
        ),
        (
            "a part with a field the protocol does not define",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[{"text":"class","classification":"keyword","start":0}]}]}}}"#,
        ),
        (
            "a part with its text twice",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[{"text":"class","text":"struct","classification":"keyword"}]}]}}}"#,
        ),
        (
            "a text that is a number",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[{"text":1,"classification":"keyword"}]}]}}}"#,
        ),
        (
            "a text that is half a character",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[{"text":"\uD834","classification":null}]}]}}}"#,
        ),
        (
            "a classification that is a number",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[{"text":"class","classification":1}]}]}}}"#,
        ),
        (
            "a code cut off inside a part",
            r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[{"text":"class","classi"#,
        ),
    ];

    for (case, line) in cases {
        // Act
        let result = decode_message_from_host(line);

        // Assert
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {:?}", result.as_ref().map(|_| ()));
    }
}

/// Covers GODEF-010.
#[test]
fn decode_message_from_host_when_a_symbol_location_answer_is_empty_should_decode_no_locations() {
    // Act
    let result =
        decode_message_from_host(r#"{"type":"symbolLocationResponse","body":{"requestId":1,"outcome":{"kind":"completed","symbol":"","locations":[]}}}"#);

    // Assert
    let Ok(MessageFromHost::SymbolLocationResponse(response)) = result else {
        panic!("a well-formed answer decodes: {:?}", result.as_ref().map(|_| ()));
    };
    assert!(matches!(&response.outcome, SymbolLocationOutcome::Completed { symbol, locations } if symbol.is_empty() && locations.is_empty()));
}

/// Covers GODEF-015.
#[test]
fn decode_message_from_host_when_a_symbol_location_answer_has_a_code_should_decode_its_parts_in_order() {
    // Act
    let result = decode_message_from_host(concat!(
        r#"{"type":"symbolLocationResponse","body":{"requestId":9,"outcome":{"kind":"completed","symbol":"ValueObject","locations":[{"path":"C:/Sample/Shelf.cs","startLine":3,"startColumn":14,"endLine":3,"endColumn":19,"#,
        r#""code":[{"text":"class","classification":"keyword"},{"text":" ","classification":null},{"text":"Shelf","classification":"type.class"}]}]}}}"#,
    ));

    // Assert
    let Ok(MessageFromHost::SymbolLocationResponse(response)) = result else {
        panic!("a well-formed answer decodes: {:?}", result.as_ref().map(|_| ()));
    };
    let SymbolLocationOutcome::Completed { locations, .. } = &response.outcome else {
        panic!("the outcome is the completed one sent: {:?}", response.outcome);
    };
    let parts: Vec<(&str, Option<&str>)> =
        locations.iter().flat_map(|location| &location.code).map(|part| (part.text.as_str(), part.classification.as_deref())).collect();
    assert_eq!(parts, [("class", Some("keyword")), (" ", None), ("Shelf", Some("type.class"))]);
}

/// Covers GODEF-015.
#[test]
fn decode_message_from_host_when_a_symbol_location_code_is_huge_should_decode_every_part() {
    // Arrange
    let part_count = 20_000_usize;
    let part_texts: Vec<String> = (0..part_count).map(|number| format!(r#"{{"text":"é𝄞\u0000{number}","classification":null}}"#)).collect();
    let line = format!(
        r#"{{"type":"symbolLocationResponse","body":{{"requestId":1,"outcome":{{"kind":"completed","symbol":"ValueObject","locations":[{{"path":"a","startLine":1,"startColumn":1,"endLine":1,"endColumn":1,"code":[{}]}}]}}}}}}"#,
        part_texts.join(",")
    );

    // Act
    let result = decode_message_from_host(&line);

    // Assert
    let Ok(MessageFromHost::SymbolLocationResponse(response)) = result else {
        panic!("a huge but well-formed code decodes: {:?}", result.as_ref().map(|_| ()));
    };
    let SymbolLocationOutcome::Completed { locations, .. } = &response.outcome else {
        panic!("the outcome is the completed one sent: {:?}", response.outcome);
    };
    let parts: Vec<&str> = locations.iter().flat_map(|location| &location.code).map(|part| part.text.as_str()).collect();
    assert_eq!(parts.len(), part_count);
    assert!(parts.iter().all(|text| text.starts_with("é𝄞\0")), "every part keeps its multi-byte and NUL characters");
}

#[test]
fn decode_message_from_host_when_a_build_message_is_malformed_should_return_invalid_message() {
    // Arrange
    let output_with = |project_number: &str, text: &str, diagnostic: &str| {
        format!(
            r#"{{"type":"buildOutputNotification","body":{{"requestId":1,"omittedOutputCount":0,"outputs":[{{"projectNumber":{project_number},"text":{text},"diagnostic":{diagnostic}}}]}}}}"#
        )
    };
    let diagnostic_at = |line: &str| {
        format!(
            r#"{{"severity":"error","code":null,"text":"a","tool":null,"file":null,"line":{line},"column":null,"endLine":null,"endColumn":null,"targetFramework":null,"helpAddress":null}}"#
        )
    };
    let response_with = |outcome: &str, count: &str| {
        format!(
            r#"{{"type":"buildSolutionResponse","body":{{"requestId":1,"outcome":{outcome},"succeededCount":{count},"failedCount":0,"upToDateCount":0,"skippedCount":0,"errorCount":0,"warningCount":0,"durationMilliseconds":0}}}}"#
        )
    };
    let cases = [
        ("a negative project number", output_with("-1", r#""a""#, "null")),
        ("a project number past 32 bits", output_with("4294967296", r#""a""#, "null")),
        ("an output without its text", output_with("1", "null", "null")),
        ("a text that is half a character", output_with("1", r#""\uD834""#, "null")),
        ("a diagnostic that is text", output_with("1", r#""a""#, r#""error CS0103""#)),
        ("a negative line", output_with("1", r#""a""#, &diagnostic_at("-1"))),
        ("a line that is not whole", output_with("1", r#""a""#, &diagnostic_at("1.5"))),
        ("an outcome that is a number", response_with("1", "0")),
        ("an outcome the protocol does not define", response_with(r#""crashed""#, "0")),
        ("a negative count", response_with(r#""failed""#, "-1")),
        ("outputs that are not a list", r#"{"type":"buildOutputNotification","body":{"requestId":1,"omittedOutputCount":0,"outputs":{}}}"#.to_owned()),
        ("a truncated batch", r#"{"type":"buildOutputNotification","body":{"requestId":1,"omittedOutputCount":0,"outputs":[{"projectNumber":1,"te"#.to_owned()),
    ];

    for (case, line) in cases {
        // Act
        let result = decode_message_from_host(&line);

        // Assert
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {case}, unexpected result: {:?}", result.as_ref().map(|_| ()));
    }
}

#[test]
fn decode_message_from_host_when_completion_list_is_huge_should_decode_every_entry() {
    // Arrange
    let entry_count = 20_000_usize;
    let entry = concat!(
        r#"{"id":ID,"displayText":"é𝄞\u0000ID","displaySuffix":"<>","secondaryText":"System.Text","filterText":"é𝄞ID","sortText":"é𝄞ID","#,
        r#""kind":"class","accessibility":"internal","isFromUnimportedNamespace":true,"isPreselected":false,"insertionText":null}"#,
    );
    let entry_texts: Vec<String> = (0..entry_count).map(|id| entry.replace("ID", &id.to_string())).collect();
    let line = format!(
        r#"{{"type":"completionResponse","body":{{"requestId":1,"outcome":{{"kind":"completed","start":0,"end":3,"entries":[{}],"isSuggestionModeRequired":false}}}}}}"#,
        entry_texts.join(",")
    );

    // Act
    let result = decode_message_from_host(&line);

    // Assert
    let Ok(MessageFromHost::CompletionResponse(response)) = result else {
        panic!("a huge but well-formed completion list decodes: {:?}", result.as_ref().map(|_| ()));
    };
    let CompletionOutcome::Completed { entries, .. } = response.outcome else {
        panic!("the outcome is the completed one sent: {:?}", response.outcome);
    };
    assert_eq!(entries.len(), entry_count);
    assert!(entries.iter().all(|decoded| decoded.display_text.starts_with("é𝄞\0")), "every entry keeps its multi-byte and NUL characters");
}
