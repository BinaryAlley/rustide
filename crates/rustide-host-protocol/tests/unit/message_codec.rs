//! Unit tests for the message framing.

use std::collections::BTreeMap;

use crate::{
    HostReadyNotification, MessageFromHost, ProtocolError, decode_message_from_host, encode_message_line,
    message_codec::{MAXIMUM_NESTING, is_nested_too_deeply},
};

#[test]
fn encode_message_line_when_called_should_produce_one_line_ending_with_a_line_feed() {
    // Arrange
    let message = MessageFromHost::HostReadyNotification(HostReadyNotification { protocol_version: 1 });

    // Act
    let line = encode_message_line(&message).expect("a message always encodes");

    // Assert
    assert!(line.ends_with('\n'));
    assert_eq!(line.matches('\n').count(), 1);
}

#[test]
fn decode_message_from_host_when_line_ends_with_line_feeds_should_ignore_them() {
    // Arrange
    let cases = ["\n", "\r\n", ""];

    for ending in cases {
        let line = format!(r#"{{"type":"hostReadyNotification","body":{{"protocolVersion":1}}}}{ending}"#);

        // Act
        let message = decode_message_from_host(&line);

        // Assert
        assert_eq!(message, Ok(MessageFromHost::HostReadyNotification(HostReadyNotification { protocol_version: 1 })), "case: {ending:?}");
    }
}

#[test]
fn decode_message_from_host_when_line_is_not_a_message_should_return_invalid_message() {
    // Arrange
    let cases = ["", "not json", "{}", r#"{"type":"evaluateProjectsRequest","body":{"requestId":1,"solutionPath":"a","projectPaths":[]}}"#];

    for line in cases {
        // Act
        let result = decode_message_from_host(line);

        // Assert
        assert!(matches!(result, Err(ProtocolError::InvalidMessage { .. })), "case: {line:?}, unexpected result: {result:?}");
    }
}

#[test]
fn encode_message_line_when_value_cannot_be_json_should_return_encoding_failed() {
    // Arrange
    let mut map = BTreeMap::new();
    map.insert(vec![1_u8], 1_u8);

    // Act
    let result = encode_message_line(&map);

    // Assert
    assert!(matches!(result, Err(ProtocolError::EncodingFailed { .. })), "unexpected result: {result:?}");
}

/// Covers EXPREAD-013: levels are counted without what stands in texts, and a line that is too deep is refused before the parser calls itself for each level.
#[test]
fn is_nested_too_deeply_when_levels_are_counted_should_leave_out_texts() {
    // Arrange
    let lists = |count: usize| format!("{}{}", "[".repeat(count), "]".repeat(count));
    let cases = [
        ("nothing", String::new(), false),
        ("as many as are taken", lists(MAXIMUM_NESTING), false),
        ("one more", lists(MAXIMUM_NESTING + 1), true),
        ("lists that never end", "[".repeat(1_000_000), true),
        ("lists beside each other", format!("[{}[]]", "[],".repeat(10_000)), false),
        ("brackets in a text", format!(r#"{{"a":"{}"}}"#, r#"[{\"\\"#.repeat(1_000)), false),
        ("brackets behind a text that ends with a backslash", format!(r#"["\\",{}]"#, lists(MAXIMUM_NESTING)), true),
        ("more ends than beginnings", format!("{}{}", "]".repeat(5), lists(MAXIMUM_NESTING)), false),
    ];

    for (case, line, expected) in cases {
        // Act
        let is_too_deep = is_nested_too_deeply(&line);

        // Assert
        assert_eq!(is_too_deep, expected, "case: {case}");
    }
}
