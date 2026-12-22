//! Hostile-input tests for [`rustide_debug_adapter::DebugAdapterClient`] and the framing it reads: bytes that no well-behaved debugger writes.

use std::io::BufReader;

use rustide_debug_adapter::{
    AdapterRequest, DebugAdapterError, DebugAdapterEvent, MAXIMUM_MESSAGE_LENGTH, decode_message, fixtures::FakeDebugAdapter, read_adapter_message,
};
use serde_json::json;

#[test]
fn read_adapter_message_when_the_header_is_hostile_should_return_an_error_without_reading_a_body() {
    // Arrange
    let endless_header = vec![b'a'; 1_048_576];
    let cases: [(&str, &[u8]); 6] = [
        ("a header line of 1 MB", &endless_header),
        ("a length over what a number holds", b"Content-Length: 99999999999999999999999999\r\n\r\n"),
        ("the largest length a number holds", b"Content-Length: 18446744073709551615\r\n\r\n"),
        ("a header that is not UTF-8", b"Content-Length: \xFF\xFE\r\n\r\n"),
        ("a NUL character in the header", b"Content-Length: 2\0\r\n\r\n{}"),
        ("a byte-order mark before the header", b"\xEF\xBB\xBFContent-Length: 2\r\n\r\n{}"),
    ];

    for (case, bytes) in cases {
        // Act
        let message = read_adapter_message(&mut BufReader::new(bytes));

        // Assert
        let is_typed_error = matches!(message, Err(DebugAdapterError::MalformedHeader { .. } | DebugAdapterError::MessageTooLarge { .. }));
        assert!(is_typed_error, "case: {case}, unexpected result: {:?}", message.map(|body| body.map(|read| read.len())));
    }
}

#[test]
fn read_adapter_message_when_the_message_is_as_long_as_the_limit_should_return_all_of_it() {
    // Arrange
    let length = usize::try_from(MAXIMUM_MESSAGE_LENGTH).expect("the limit fits the address space");
    let mut bytes = format!("Content-Length: {length}\r\n\r\n").into_bytes();
    bytes.resize(bytes.len() + length, b' ');

    // Act
    let message = read_adapter_message(&mut BufReader::new(bytes.as_slice()));

    // Assert
    assert_eq!(message.map(|body| body.map(|read| read.len())), Ok(Some(length)));
}

#[test]
fn decode_message_when_the_body_is_hostile_should_return_malformed_message() {
    // Arrange
    let deep_nesting = format!(r#"{{"seq":1,"type":"event","event":"output","body":{}{}}}"#, "[".repeat(1_000), "]".repeat(1_000));
    let one_megabyte_of_the_wrong_type = format!(r#"{{"seq":"{}","type":"event","event":"output"}}"#, "a".repeat(1_048_576));
    let cases = [
        ("truncated", r#"{"seq":1,"type":"event","eve"#.to_owned()),
        ("wrong type", r#"{"seq":1,"type":"response","request_seq":"one","success":true,"command":"threads"}"#.to_owned()),
        ("missing field", r#"{"seq":1,"type":"response","success":true,"command":"threads"}"#.to_owned()),
        ("duplicate key", r#"{"seq":1,"seq":2,"type":"event","event":"exited"}"#.to_owned()),
        ("unknown field", r#"{"seq":1,"type":"event","event":"exited","token":"abc"}"#.to_owned()),
        ("negative sequence number", r#"{"seq":-1,"type":"event","event":"exited"}"#.to_owned()),
        ("NUL character", "\0".to_owned()),
        ("byte-order mark", "\u{FEFF}{}".to_owned()),
        ("1,000 levels of nesting", deep_nesting),
        ("1 MB value of the wrong type", one_megabyte_of_the_wrong_type),
    ];

    for (case, body) in cases {
        // Act
        let message = decode_message(body.as_bytes());

        // Assert
        assert!(matches!(message, Err(DebugAdapterError::MalformedMessage { .. })), "case: {case}, unexpected result: {:?}", message.map(|_| ()));
    }
}

#[test]
fn request_when_the_debugger_writes_what_is_no_message_should_stop_it_and_fail_the_request() {
    // Arrange
    let one_megabyte_without_a_line_end = vec![b'x'; 1_048_576];
    let cases: [(&str, &[u8]); 5] = [
        ("text that is no header", b"netcoredbg: unknown option\r\n"),
        ("bytes that are not UTF-8", b"\xFF\xFE\x00\x01\r\n\r\n"),
        ("output that never ends its first line", &one_megabyte_without_a_line_end),
        ("a message of more than 16 MiB", b"Content-Length: 16777217\r\n\r\n"),
        ("a body that is not JSON", b"Content-Length: 5\r\n\r\nhello"),
    ];

    for (case, bytes) in cases {
        let fake_adapter = FakeDebugAdapter::default();
        let client = fake_adapter.client();
        let events = client.events();
        let pending = client.request(AdapterRequest::Threads);
        let mut process = fake_adapter.next_start().expect("the client starts the debugger");
        let received = process.receive_request().map(|(_, request)| request);

        // Act
        let written = process.send_bytes(bytes);

        // Assert
        assert_eq!(received, Some(AdapterRequest::Threads), "case: {case}");
        let answer = fake_adapter.wait_for(pending);
        assert!(matches!(answer, Some(Err(DebugAdapterError::AdapterStopped { .. }))), "case: {case}, unexpected answer: {answer:?}, written: {written:?}");
        let event = fake_adapter.next_event(&events);
        assert!(matches!(event, Some(DebugAdapterEvent::AdapterStopped { .. })), "case: {case}, unexpected event: {event:?}");
    }
}

#[test]
fn request_when_the_answer_lacks_what_the_request_asked_for_should_stop_the_debugger_and_fail_the_request() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let events = client.events();
    let pending = client.request(AdapterRequest::Threads);
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let (sequence, _) = process.receive_request().expect("the client writes the request");

    // Act
    let written = process.respond(sequence, "threads", &json!({"threads": [{"id": "one", "name": 1}]}));

    // Assert
    assert!(matches!(written, Ok(())), "unexpected result: {written:?}");
    let answer = fake_adapter.wait_for(pending);
    assert!(matches!(answer, Some(Err(DebugAdapterError::AdapterStopped { .. }))), "unexpected answer: {answer:?}");
    assert!(matches!(fake_adapter.next_event(&events), Some(DebugAdapterEvent::AdapterStopped { .. })));
}

#[test]
fn request_when_the_debugger_exits_in_the_middle_of_a_message_should_stop_it_and_fail_the_request() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let events = client.events();
    let pending = client.request(AdapterRequest::Threads);
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    process.send_bytes(b"Content-Length: 100\r\n\r\n{\"seq\":1,").expect("the client reads");

    // Act
    process.exit();

    // Assert
    let answer = fake_adapter.wait_for(pending);
    assert!(matches!(answer, Some(Err(DebugAdapterError::AdapterStopped { .. }))), "unexpected answer: {answer:?}");
    assert!(matches!(fake_adapter.next_event(&events), Some(DebugAdapterEvent::AdapterStopped { .. })));
}

#[test]
fn events_when_an_event_carries_what_the_protocol_does_not_give_should_stop_the_debugger_and_report_nothing_else() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let events = client.events();
    let pending = client.request(AdapterRequest::initialize());
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");

    // Act
    let written = process.send_event("stopped", &json!({"reason": "step", "threadId": "one", "allThreadsStopped": true}));

    // Assert
    assert!(matches!(written, Ok(())), "unexpected result: {written:?}");
    let event = fake_adapter.next_event(&events);
    assert!(matches!(event, Some(DebugAdapterEvent::AdapterStopped { .. })), "unexpected event: {event:?}");
    let answer = fake_adapter.wait_for(pending);
    assert!(matches!(answer, Some(Err(DebugAdapterError::AdapterStopped { .. }))), "unexpected answer: {answer:?}");
}
