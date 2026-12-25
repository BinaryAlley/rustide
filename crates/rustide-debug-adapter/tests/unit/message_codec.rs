//! Unit tests for the framing and encoding in `message_codec`.

use std::io::{self, BufReader};

use serde_json::json;

use crate::{
    AdapterRequest, DebugAdapterError, MAXIMUM_MESSAGE_LENGTH, MessageFromAdapter, decode_message, encode_refusal, encode_request, read_adapter_message,
    write_adapter_message,
};

#[test]
fn write_adapter_message_when_called_should_write_the_header_and_the_body() {
    // Arrange
    let mut written = Vec::new();

    // Act
    let result = write_adapter_message(&mut written, br#"{"seq":1}"#);

    // Assert
    assert_eq!(result, Ok(()));
    assert_eq!(written, b"Content-Length: 9\r\n\r\n{\"seq\":1}");
}

#[test]
fn write_adapter_message_when_nobody_reads_should_return_connection_failed() {
    // Arrange
    let (reader, mut writer) = io::pipe().expect("a pipe can be made");
    drop(reader);

    // Act
    let result = write_adapter_message(&mut writer, b"{}");

    // Assert
    assert!(matches!(result, Err(DebugAdapterError::ConnectionFailed { .. })), "unexpected result: {result:?}");
}

#[test]
fn read_adapter_message_when_messages_follow_each_other_should_return_each_body_and_then_the_end() {
    // Arrange
    let mut reader = BufReader::new(&b"Content-Length: 2\r\n\r\n{}Content-Length: 9\r\n\r\n{\"seq\":1}"[..]);

    // Act
    let messages = [read_adapter_message(&mut reader), read_adapter_message(&mut reader), read_adapter_message(&mut reader)];

    // Assert
    assert_eq!(messages, [Ok(Some(b"{}".to_vec())), Ok(Some(br#"{"seq":1}"#.to_vec())), Ok(None)]);
}

#[test]
fn read_adapter_message_when_the_length_is_zero_should_return_an_empty_body() {
    // Arrange
    let mut reader = BufReader::new(&b"Content-Length: 0\r\n\r\n"[..]);

    // Act
    let message = read_adapter_message(&mut reader);

    // Assert
    assert_eq!(message, Ok(Some(Vec::new())));
}

#[test]
fn read_adapter_message_when_the_header_is_not_valid_should_return_malformed_header() {
    // Arrange
    let cases: [(&str, &[u8]); 6] = [
        ("no length", b"\r\n{}"),
        ("a length that is no number", b"Content-Length: two\r\n\r\n{}"),
        ("a negative length", b"Content-Length: -2\r\n\r\n{}"),
        ("another header", b"Content-Type: json\r\n\r\n{}"),
        ("the length twice", b"Content-Length: 2\r\nContent-Length: 2\r\n\r\n{}"),
        ("a length with a sign", b"Content-Length: +2\r\n\r\n{}"),
    ];

    for (case, bytes) in cases {
        // Act
        let message = read_adapter_message(&mut BufReader::new(bytes));

        // Assert
        assert!(matches!(message, Err(DebugAdapterError::MalformedHeader { .. })), "case: {case}, unexpected result: {message:?}");
    }
}

#[test]
fn read_adapter_message_when_the_length_is_over_the_limit_should_return_message_too_large() {
    // Arrange
    // One byte more than the 1 GiB up to which a message is read past (DEBUGRUN-026).
    let announced = 1_073_741_825;
    let header = format!("Content-Length: {announced}\r\n\r\n");

    // Act
    let message = read_adapter_message(&mut BufReader::new(header.as_bytes()));

    // Assert
    assert!(announced > MAXIMUM_MESSAGE_LENGTH);
    assert!(matches!(message, Err(DebugAdapterError::MessageTooLarge { length, .. }) if length == announced), "unexpected result: {message:?}");
}

#[test]
fn read_adapter_message_when_the_stream_ends_inside_a_message_should_return_connection_failed() {
    // Arrange
    let cases: [(&str, &[u8]); 3] = [
        ("inside the header", b"Content-Len"),
        ("after the header's first line", b"Content-Length: 2\r\n"),
        ("inside the body", b"Content-Length: 9\r\n\r\n{\"se"),
    ];

    for (case, bytes) in cases {
        // Act
        let message = read_adapter_message(&mut BufReader::new(bytes));

        // Assert
        assert!(matches!(message, Err(DebugAdapterError::ConnectionFailed { .. })), "case: {case}, unexpected result: {message:?}");
    }
}

#[test]
fn encode_request_when_called_should_produce_the_wire_format() {
    // Act
    let body = encode_request(3, &AdapterRequest::Disconnect { should_end_program: true });

    // Assert
    assert_eq!(body.map(String::from_utf8), Ok(Ok(r#"{"seq":3,"type":"request","command":"disconnect","arguments":{"terminateDebuggee":true}}"#.to_owned())));
}

#[test]
fn encode_refusal_when_called_should_produce_the_wire_format() {
    // Act
    let body = encode_refusal(4, 9, "runInTerminal");

    // Assert
    assert_eq!(
        body.map(String::from_utf8),
        Ok(Ok(r#"{"seq":4,"type":"response","request_seq":9,"success":false,"command":"runInTerminal","message":"not supported"}"#.to_owned()))
    );
}

#[test]
fn decode_message_when_bytes_are_a_message_should_return_it() {
    // Act
    let message = decode_message(br#"{"seq":2,"type":"event","event":"stopped","body":{"reason":"step","threadId":1,"allThreadsStopped":true}}"#);

    // Assert
    let body = json!({"reason": "step", "threadId": 1, "allThreadsStopped": true});
    assert_eq!(message, Ok(MessageFromAdapter::Event { seq: 2, event: "stopped".to_owned(), body: Some(body) }));
}

#[test]
fn decode_message_when_bytes_are_no_message_should_return_malformed_message() {
    // Arrange
    let cases: [(&str, &[u8]); 5] = [
        ("empty", b""),
        ("not JSON", b"hello"),
        ("an unknown type", br#"{"seq":1,"type":"greeting"}"#),
        ("no sequence number", br#"{"type":"event","event":"exited"}"#),
        ("not UTF-8", b"{\"seq\":1,\"type\":\"event\",\"event\":\"\xFF\"}"),
    ];

    for (case, bytes) in cases {
        // Act
        let message = decode_message(bytes);

        // Assert
        assert!(matches!(message, Err(DebugAdapterError::MalformedMessage { .. })), "case: {case}, unexpected result: {message:?}");
    }
}
