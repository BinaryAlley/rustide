//! Unit tests for the message framing.

use std::collections::BTreeMap;

use crate::{HostReadyNotification, MessageFromHost, ProtocolError, decode_message_from_host, encode_message_line};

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
    let cases = ["", "not json", "{}", r#"{"type":"evaluateProjectsRequest","body":{"requestId":1,"solutionFolder":"a","projectPaths":[]}}"#];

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
