//! Hostile-input tests for [`rustide_debug_adapter::DebugAdapterClient`] and the framing it reads: bytes that no well-behaved debugger writes.

use std::{
    collections::BTreeSet,
    io::BufReader,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use async_channel::TryRecvError;
use rustide_debug_adapter::{
    ANSWER_TIME_LIMIT, AdapterRequest, AdapterResponse, DebugAdapterError, DebugAdapterEvent, DebuggedThread, DebuggedThreadId, MAXIMUM_MESSAGE_LENGTH,
    OutputCategory, decode_message, fixtures::FakeDebugAdapter, read_adapter_message,
};
use serde_json::{Value, json};

/// The longest message of a debugger that is still one, as DEBUGRUN-026 has it: 16 MiB.
const SIXTEEN_MIB: usize = 16 * 1024 * 1024;

/// A time limit for a request that is never answered, so that its test does not wait the 20 seconds of DEBUGRUN-026.
const SHORT_TIME_LIMIT: Duration = Duration::from_millis(20);

/// How long a test waits for a thread of its own that plays the debugger. It only guards against a test hanging; no test asserts how long anything takes.
const WAIT_LIMIT: Duration = Duration::from_secs(10);

/// How a debugger writes the bytes of an answer: behind which header, and with what around them.
type Framing = fn(&[u8]) -> Vec<u8>;

/// What a debugger sends that nothing asked for, given the number of the request that waits for its answer.
type Unasked = fn(u64) -> Value;

/// Returns `body` behind the header line `header`, as a debugger writes a message.
fn framed(header: &str, body: &[u8]) -> Vec<u8> {
    [header.as_bytes(), b"\r\n\r\n", body].concat()
}

/// Returns `body` behind the header that tells its length, as a well-behaved debugger writes a message.
fn well_framed(body: &[u8]) -> Vec<u8> {
    framed(&format!("Content-Length: {}", body.len()), body)
}

/// Returns the list of the one thread `id` with the name `name`, as the protocol writes it in the answer to the request for the threads.
fn threads_body(id: i64, name: &str) -> Value {
    json!({"threads": [{"id": id, "name": name}]})
}

/// Returns what a client makes of the answer that holds [`threads_body`].
fn threads_answer(id: i64, name: &str) -> AdapterResponse {
    AdapterResponse::Threads(vec![DebuggedThread { id: DebuggedThreadId::new(id), name: name.to_owned() }])
}

/// Returns the answer to the request `sequence` that lists the one thread `id` with the name `name`, as the protocol writes it.
fn threads_response(sequence: u64, id: i64, name: &str) -> Value {
    json!({"type": "response", "request_seq": sequence, "success": true, "command": "threads", "body": threads_body(id, name)})
}

/// Returns whether `answer` is `own`, the answer that the debugger gave to its request, or says that the debugger stopped.
fn is_own_or_the_end(answer: Option<&Result<AdapterResponse, DebugAdapterError>>, own: &AdapterResponse) -> bool {
    matches!(answer, Some(Ok(response)) if response == own) || matches!(answer, Some(Err(DebugAdapterError::AdapterStopped { .. })))
}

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

/// Covers DEBUGRUN-026: what is no message of the protocol ends the debugger, also when the bytes hold the answer that was asked for behind a length that is
/// missing, is no number or does not fit them. The request fails, the events tell that the debugger stopped, and the connection to the debugger is closed,
/// which is what ends its process.
#[test]
fn request_when_the_debugger_writes_what_is_no_message_should_close_the_connection_to_it() {
    // Arrange
    let cases: [(&str, Framing); 11] = [
        ("no length", |answer| framed("Content-Type: application/json", answer)),
        ("an empty length", |answer| framed("Content-Length: ", answer)),
        ("a length that is no number", |answer| framed("Content-Length: many", answer)),
        ("a negative length", |answer| framed(&format!("Content-Length: -{}", answer.len()), answer)),
        ("a length with a fraction", |answer| framed(&format!("Content-Length: {}.0", answer.len()), answer)),
        ("a length smaller than the answer", |answer| framed(&format!("Content-Length: {}", answer.len().saturating_sub(7)), answer)),
        ("a length larger than the answer", |answer| {
            let header = format!("Content-Length: {}", answer.len().saturating_add(7));
            [framed(&header, answer), well_framed(br#"{"seq":2,"type":"event","event":"initialized"}"#)].concat()
        }),
        ("one byte more than 16 MiB, of which none has come", |_| framed(&format!("Content-Length: {}", SIXTEEN_MIB.saturating_add(1)), b"")),
        ("a body that is a list", |_| well_framed(b"[]")),
        ("a message of a type that the protocol does not have", |_| well_framed(br#"{"seq":1,"type":"greeting"}"#)),
        ("an event without a name", |_| well_framed(br#"{"seq":1,"type":"event"}"#)),
    ];

    for (case, written_as) in cases {
        let fake_adapter = FakeDebugAdapter::default();
        let client = fake_adapter.client();
        let events = client.events();
        let pending = client.request(AdapterRequest::Threads);
        let mut process = fake_adapter.next_start().expect("the client starts the debugger");
        let (sequence, _) = process.receive_request().expect("the client writes the request");
        let mut answer_fields = threads_response(sequence, 1, "main");
        answer_fields["seq"] = json!(1);
        let answer_bytes = serde_json::to_vec(&answer_fields).expect("the answer can be written");

        // Act
        let written = process.send_bytes(&written_as(&answer_bytes));

        // Assert
        let answer = fake_adapter.wait_for(pending);
        assert!(matches!(answer, Some(Err(DebugAdapterError::AdapterStopped { .. }))), "case: {case}, unexpected answer: {answer:?}, written: {written:?}");
        let event = fake_adapter.next_event(&events);
        assert!(matches!(event, Some(DebugAdapterEvent::AdapterStopped { .. })), "case: {case}, unexpected event: {event:?}");
        assert!(process.wait_until_closed(), "case: {case}: the connection to the debugger is still open");
    }
}

/// Covers DEBUGRUN-026: a message is at most 16 MiB long, so one of exactly 16 MiB is a message like any other. The client reads all of it, reports it, and
/// goes on with the debugger.
#[test]
fn events_when_an_event_is_exactly_16_mib_long_should_report_all_of_it_and_go_on() {
    // Arrange
    let (before_the_text, after_the_text) = (r#"{"seq":1,"type":"event","event":"output","body":{"category":"stdout","output":""#, r#""}}"#);
    let text = "a".repeat(SIXTEEN_MIB.saturating_sub(before_the_text.len()).saturating_sub(after_the_text.len()));
    let body = [before_the_text, text.as_str(), after_the_text].concat();
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let events = client.events();
    let pending = client.request(AdapterRequest::Threads);
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let (sequence, _) = process.receive_request().expect("the client writes the request");

    // Act
    let written = process.send_bytes(&well_framed(body.as_bytes()));

    // Assert
    assert_eq!(body.len(), SIXTEEN_MIB);
    assert!(written.is_ok(), "the client did not read the message: {written:?}");
    let event = fake_adapter.next_event(&events);
    let reported_length =
        if let Some(DebugAdapterEvent::Output { category: OutputCategory::StandardOutput, text: reported }) = &event { Some(reported.len()) } else { None };
    assert_eq!(reported_length, Some(text.len()), "the event is not the output of the program with all of its text");
    process.send_message(&threads_response(sequence, 1, "main")).expect("the client still reads");
    assert_eq!(fake_adapter.wait_for(pending), Some(Ok(threads_answer(1, "main"))));
}

/// Covers DEBUGRUN-026: the limits of the client that Rustide makes are those of the specification: 16 MiB for a message and 20 seconds for an answer.
#[test]
fn start_when_rustide_makes_the_client_should_give_it_the_limits_of_the_specification() {
    // Arrange
    let sixteen_mib = u64::try_from(SIXTEEN_MIB).ok();

    // Act
    let limits = (Some(MAXIMUM_MESSAGE_LENGTH), ANSWER_TIME_LIMIT);

    // Assert
    assert_eq!(limits, (sixteen_mib, Duration::from_secs(20)));
}

/// Covers DEBUGRUN-026 and DEBUGRUN-027. The specification does not say what becomes of a debugger that sends what nothing asked for: an answer to a request
/// that was never made or that has its answer already, or an event that the protocol does not have. Whichever it is, no request ends with what was meant for
/// another one: each ends with its own answer, or with the end of the debugger.
#[test]
fn request_when_the_debugger_sends_what_nothing_asked_for_should_end_with_its_own_answer_or_with_the_end_of_the_debugger() {
    // Arrange
    let cases: [(&str, bool, Unasked); 6] = [
        ("an answer to a request that was never made", false, |waiting| threads_response(waiting.saturating_add(1_000), 66, "stranger")),
        ("an answer to the request that comes next", false, |waiting| threads_response(waiting.saturating_add(1), 66, "stranger")),
        ("an answer to a request with the number zero", false, |_| threads_response(0, 66, "stranger")),
        (
            "a refusal of a request that was never made",
            false,
            |waiting| json!({"type": "response", "request_seq": waiting.saturating_add(1_000), "success": false, "command": "threads", "message": "no such request"}),
        ),
        ("a second answer to a request that has its answer", true, |waiting| threads_response(waiting, 66, "stranger")),
        ("an event that the protocol does not have", false, |_| json!({"type": "event", "event": "weatherChanged", "body": {"sky": ["grey", 7]}})),
    ];

    for (case, is_sent_after_the_answer, unasked) in cases {
        let fake_adapter = FakeDebugAdapter::default();
        let client = fake_adapter.client();
        let first = client.request(AdapterRequest::Threads);
        let mut process = fake_adapter.next_start().expect("the client starts the debugger");
        let (waiting, _) = process.receive_request().expect("the client writes the request");
        let own = threads_response(waiting, 1, "main");
        let messages = if is_sent_after_the_answer { [own, unasked(waiting)] } else { [unasked(waiting), own] };

        // Act
        let written = messages.map(|message| process.send_message(&message).is_ok());
        let first_answer = fake_adapter.wait_for(first);
        let second = client.request(AdapterRequest::Threads);
        let is_second_answered = process.receive_request().is_some_and(|(sequence, _)| process.send_message(&threads_response(sequence, 2, "worker")).is_ok());
        let second_answer = fake_adapter.wait_for(second);

        // Assert
        let first_own = threads_answer(1, "main");
        assert!(is_own_or_the_end(first_answer.as_ref(), &first_own), "case: {case}, first answer: {first_answer:?}, written: {written:?}");
        let second_own = threads_answer(2, "worker");
        assert!(
            is_own_or_the_end(second_answer.as_ref(), &second_own),
            "case: {case}, second answer: {second_answer:?}, answered by the debugger: {is_second_answered}"
        );
    }
}

/// Covers DEBUGRUN-026: a debugger that goes on reporting while it leaves a request without an answer does not answer. What it reports is no answer, so the
/// limit of the request runs out all the same, the debugger is stopped, and it can write nothing more. Nothing has to be fast here: the request is never
/// answered, and the debugger reports for as long as the client reads.
#[test]
fn request_when_the_debugger_reports_but_never_answers_should_stop_it_when_the_limit_is_over() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client_with_time_limit(SHORT_TIME_LIMIT);
    let pending = client.request(AdapterRequest::Threads);
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let is_over = Arc::new(AtomicBool::new(false));
    let is_over_for_the_debugger = Arc::clone(&is_over);
    let (hand_back, debuggers) = mpsc::channel();
    thread::spawn(move || {
        let line = json!({"category": "stdout", "output": "still here\n"});
        while !is_over_for_the_debugger.load(Ordering::Relaxed) && process.send_event("output", &line).is_ok() {
            thread::park_timeout(Duration::from_millis(1));
        }
        drop(hand_back.send(process));
    });

    // Act
    let answer = fake_adapter.wait_for(pending);

    // Assert
    is_over.store(true, Ordering::Relaxed);
    let silenced = debuggers.recv_timeout(WAIT_LIMIT).ok();
    assert!(matches!(answer, Some(Err(DebugAdapterError::AdapterStopped { .. }))), "unexpected answer: {answer:?}");
    assert!(silenced.is_some_and(|mut debugger| debugger.wait_until_closed()), "the connection to the debugger is still open");
}

/// Covers DEBUGRUN-027 and DEBUGRUN-026: each request that is no longer wanted is cancelled at the debugger with its own number. A debugger that refuses to
/// cancel, as one that cannot does, has sent a message of the protocol, so nothing ends. Whatever it still answers to the requests that were let go, an
/// answer or a refusal, is dropped: the next request gets its own answer, and nothing is reported.
#[test]
fn request_when_several_answers_are_dropped_should_cancel_each_and_drop_what_the_debugger_still_answers() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let events = client.events();
    let threads = client.request(AdapterRequest::Threads);
    let frames = client.request(AdapterRequest::StackTrace { thread_id: DebuggedThreadId::new(1), first_frame: 0, frame_limit: 20 });
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let (threads_sequence, _) = process.receive_request().expect("the client writes the first request");
    let (frames_sequence, _) = process.receive_request().expect("the client writes the second request");

    // Act
    drop(frames);
    drop(threads);
    let cancellations: Vec<(u64, AdapterRequest)> = (0..2).filter_map(|_| process.receive_request()).collect();

    // Assert
    let cancelled: BTreeSet<u64> =
        cancellations.iter().filter_map(|(_, request)| if let AdapterRequest::Cancel { request_id } = request { Some(*request_id) } else { None }).collect();
    assert_eq!(cancelled, BTreeSet::from([threads_sequence, frames_sequence]), "cancellations: {cancellations:?}");
    for (sequence, _) in &cancellations {
        process.refuse(*sequence, "cancel", "CancelRequest is not supported").expect("the client reads");
    }
    process.send_message(&threads_response(threads_sequence, 66, "late")).expect("the client reads");
    process.refuse(frames_sequence, "stackTrace", "the request was cancelled").expect("the client reads");
    let next = client.request(AdapterRequest::Threads);
    let (next_sequence, _) = process.receive_request().expect("the client goes on after the cancellations");
    process.send_message(&threads_response(next_sequence, 1, "main")).expect("the client reads");
    assert_eq!(fake_adapter.wait_for(next), Some(Ok(threads_answer(1, "main"))));
    assert_eq!(events.try_recv(), Err(TryRecvError::Empty), "something was reported although nothing happened");
}
