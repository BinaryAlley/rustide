//! Unit tests for the framing and encoding in `message_codec`.

use std::io::{self, BufRead, BufReader, Read};

use serde_json::json;

use crate::{
    AdapterRequest, DebugAdapterError, MAXIMUM_MESSAGE_LENGTH, MessageFromAdapter, decode_message, encode_refusal, encode_request,
    incoming_message::IncomingMessage, long_message::LongMessage, message_codec::read_incoming_message, read_adapter_message, write_adapter_message,
};

/// A reader that is interrupted before each piece it gives, as the operating system may do with any read.
struct InterruptedReader<Inner> {
    /// What is read.
    inner: Inner,
    /// Whether the next read is interrupted.
    is_interrupted: bool,
}

impl<Inner: BufRead> Read for InterruptedReader<Inner> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.fill_buf()?;
        self.is_interrupted = true;
        self.inner.read(buffer)
    }
}

impl<Inner: BufRead> BufRead for InterruptedReader<Inner> {
    fn fill_buf(&mut self) -> io::Result<&[u8]> {
        if self.is_interrupted {
            self.is_interrupted = false;
            return Err(io::ErrorKind::Interrupted.into());
        }
        self.inner.fill_buf()
    }

    fn consume(&mut self, count: usize) {
        self.is_interrupted = true;
        self.inner.consume(count);
    }
}

/// Returns `body` behind the header that tells its length.
fn framed(body: &str) -> String {
    format!("Content-Length: {}\r\n\r\n{body}", body.len())
}

/// Returns an event whose text alone is as long as the longest message that is kept, so that the event is longer.
fn long_event() -> String {
    format!(r#"{{"type":"event","event":"output","body":"{}"}}"#, "a".repeat(usize::try_from(MAXIMUM_MESSAGE_LENGTH).unwrap_or(usize::MAX)))
}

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

/// Covers DEBUGRUN-026: a message that is too long is read past to its end, also when the reads are interrupted, and each of its pieces is told. The one
/// behind it is kept.
#[test]
fn read_incoming_message_when_the_message_is_too_long_should_read_past_it_and_keep_the_next() {
    // Arrange
    let body = long_event();
    let bytes = [framed(&body), framed("{}")].concat();
    let mut reader = InterruptedReader { inner: BufReader::new(bytes.as_bytes()), is_interrupted: false };
    let mut piece_count = 0;

    // Act
    let long = read_incoming_message(&mut reader, || piece_count += 1);
    let long_piece_count = piece_count;
    let next = read_incoming_message(&mut reader, || piece_count += 1);
    let end = read_incoming_message(&mut reader, || piece_count += 1);

    // Assert
    let length = u64::try_from(body.len()).unwrap_or_default();
    assert_eq!(long, Ok(Some(IncomingMessage::PassedOver { message: LongMessage::Event { name: Some("output".to_owned()) }, length })));
    assert_eq!((next, end), (Ok(Some(IncomingMessage::Kept(b"{}".to_vec()))), Ok(None)));
    assert!(long_piece_count > 1, "the message came in {long_piece_count} pieces");
    assert_eq!(piece_count, long_piece_count, "a message that is kept was told in pieces");
}

/// Returns the text of a message of the kind that `fields` tell whose lists and objects lie `levels` deep in each other, itself being the first.
fn nested(fields: &str, levels: usize) -> String {
    let lists = levels.saturating_sub(1);
    format!(r#"{{{fields},"body":{}{},"seq":1}}"#, "[".repeat(lists), "]".repeat(lists))
}

/// Covers DEBUGRUN-026: a message that is 128 levels deep is kept and can be read, and of one that is deeper only what it was is told, however deep it is. The
/// one behind it is kept.
#[test]
fn read_incoming_message_when_the_message_is_nested_too_deeply_should_tell_what_it_was_and_keep_the_next() {
    // Arrange
    let event = r#""type":"event","event":"output""#;
    let answer = r#""type":"response","request_seq":7"#;
    let deepest = nested(event, 128);
    let too_deep = [
        (nested(event, 129), LongMessage::Event { name: Some("output".to_owned()) }),
        (nested(answer, 1_000_000), LongMessage::Answer { request_sequence: 7 }),
    ];
    let bytes = [framed(&deepest), framed(&too_deep[0].0), framed(&too_deep[1].0), framed("{}")].concat();
    let mut reader = BufReader::new(bytes.as_bytes());

    // Act
    let messages: Vec<_> = (0..4).map(|_| read_incoming_message(&mut reader, || {})).collect();
    let read = decode_message(deepest.as_bytes());

    // Assert
    let expected = [
        IncomingMessage::Kept(deepest.into_bytes()),
        IncomingMessage::NestedTooDeeply(too_deep[0].1.clone()),
        IncomingMessage::NestedTooDeeply(too_deep[1].1.clone()),
        IncomingMessage::Kept(b"{}".to_vec()),
    ];
    assert_eq!(messages, expected.map(|message| Ok(Some(message))));
    assert!(matches!(&read, Ok(MessageFromAdapter::Event { event: name, body: Some(_), .. }) if name == "output"), "unexpected result: {read:?}");
}

/// Covers DEBUGRUN-026: a message that is nested too deeply and does not tell what it is, or is a request, is the debugger breaking down.
#[test]
fn read_incoming_message_when_a_deep_message_does_not_tell_what_it_is_should_return_malformed_message() {
    for fields in [r#""kind":1"#, r#""type":"response""#, r#""type":"request","command":"runInTerminal""#] {
        // Act
        let message = read_incoming_message(&mut BufReader::new(framed(&nested(fields, 200)).as_bytes()), || {});

        // Assert
        assert!(matches!(message, Err(DebugAdapterError::MalformedMessage { .. })), "fields: {fields}, unexpected result: {message:?}");
    }
}

/// Covers DEBUGRUN-026: a stream that ends inside of a message that is too long is broken, also when the message had told its kind.
#[test]
fn read_incoming_message_when_the_stream_ends_inside_a_message_that_is_too_long_should_return_connection_failed() {
    // Arrange
    let bytes = framed(&long_event());
    let cut_off = bytes.get(..bytes.len() - 1).unwrap_or_default();

    // Act
    let message = read_incoming_message(&mut BufReader::new(cut_off.as_bytes()), || {});

    // Assert
    assert!(matches!(message, Err(DebugAdapterError::ConnectionFailed { .. })), "unexpected result: {message:?}");
}

/// Covers DEBUGRUN-026: one byte more than 1 GiB is not read past.
#[test]
fn read_incoming_message_when_the_length_is_over_1_gib_should_return_message_too_large() {
    // Arrange
    let announced = 1_073_741_825;
    let header = format!("Content-Length: {announced}\r\n\r\n");

    // Act
    let message = read_incoming_message(&mut BufReader::new(header.as_bytes()), || {});

    // Assert
    assert_eq!(message, Err(DebugAdapterError::MessageTooLarge { length: announced, maximum: announced - 1 }));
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
    let cases: [(&str, &[u8]); 6] = [
        ("something behind the message", br#"{"seq":1,"type":"event","event":"exited"} {}"#),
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
