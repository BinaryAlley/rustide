//! Hostile-input tests for [`rustide_host_protocol::decode_message_from_host`]: lines that no well-behaved host writes.

use rustide_host_protocol::{CompletionOutcome, MessageFromHost, ProtocolError, decode_message_from_host};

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
