//! Hostile-input tests for [`rustide_host_protocol::decode_message_from_host`]: lines that no well-behaved host writes.

use rustide_host_protocol::{ProtocolError, decode_message_from_host};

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
