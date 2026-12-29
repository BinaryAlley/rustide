//! Hostile-input tests for [`rustide_debug_adapter::DebugAdapterClient`] and the framing it reads: bytes that no well-behaved debugger writes.

use std::{
    collections::BTreeSet,
    io::{self, BufReader, Cursor, Read},
    process,
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use async_channel::{Receiver, TryRecvError};
use rustide_debug_adapter::{
    ANSWER_TIME_LIMIT, AdapterConnection, AdapterRequest, AdapterResponse, BreakpointLine, CallFrameId, DebugAdapterClient, DebugAdapterError,
    DebugAdapterEvent, DebuggedThread, DebuggedThreadId, MAXIMUM_MESSAGE_LENGTH, OutputCategory, SourceFile, decode_message, fixtures::FakeDebugAdapter,
    read_adapter_message,
};
use rustide_platform::ProcessMeter;
use serde_json::{Value, json};

/// The longest message of a debugger that is kept, as DEBUGRUN-026 has it: 16 MiB.
const SIXTEEN_MIB: usize = 16 * 1024 * 1024;

/// The longest message of a debugger that is read past, as DEBUGRUN-026 has it: 1 GiB.
const ONE_GIB: usize = 1024 * 1024 * 1024;

/// The length of a text that alone makes a message longer than [`SIXTEEN_MIB`].
const LONG_TEXT_LENGTH: usize = 17_000_000;

/// How much longer than [`LONG_TEXT_LENGTH`] the text is whose memory is measured, so that what the rest of the process uses is small beside it.
const MEASURED_TEXT_LENGTH: u64 = 128 * 1024 * 1024;

/// A time limit for a request that is never answered, so that its test does not wait the 20 seconds of DEBUGRUN-026.
const SHORT_TIME_LIMIT: Duration = Duration::from_millis(20);

/// A time limit for a request whose answer arrives slowly. It is shorter than that of DEBUGRUN-026, so that the test is over sooner, and far longer than the
/// pauses between two pieces of the answer, also on a busy machine.
const SLOW_ARRIVAL_TIME_LIMIT: Duration = Duration::from_secs(5);

/// How long a test waits for a thread of its own that plays the debugger. It only guards against a test hanging; no test asserts how long anything takes.
const WAIT_LIMIT: Duration = Duration::from_secs(10);

/// How a debugger writes the bytes of an answer: behind which header, and with what around them.
type Framing = fn(&[u8]) -> Vec<u8>;

/// What a debugger sends that nothing asked for, given the number of the request that waits for its answer.
type Unasked = fn(u64) -> Value;

/// How a debugger writes the very long answer to the request with the first number, while the request with the second number waits too, around a long text.
type LongAnswer = fn(u64, u64, &str) -> String;

/// How a debugger writes a very long message around a long text, while the request with the number waits.
type LongMessage = fn(u64, &str) -> String;

/// Very long answers: the fields in every order, and texts and nested values that look like the fields that tell whose answer it is.
const LONG_ANSWERS: [(&str, LongAnswer); 12] = [
    ("the fields in the usual order", |own, _, text| usual_long_answer(own, text)),
    ("the kind and the number behind the long text", |own, _, text| {
        format!(r#"{{"body":{{"threads":[{{"id":1,"name":"{text}"}}]}},"command":"threads","success":true,"request_seq":{own},"type":"response","seq":1}}"#)
    }),
    ("the long text between the number and the kind", |own, _, text| {
        format!(r#"{{"request_seq":{own},"body":{{"name":"{text}"}},"type":"response","seq":1,"success":true,"command":"threads"}}"#)
    }),
    ("white space around everything", |own, _, text| {
        format!("\r\n{{ \"body\" :\t[ \"{text}\" ] ,\r\n \"type\" \n:\n \"response\" , \"request_seq\"\t:  {own}\r\n , \"seq\" : 1 }}\n")
    }),
    ("a text that looks like the fields", |own, other, text| {
        let fields = format!(r#"\",\"request_seq\":{other},\"type\":\"event\",\"event\":\"output\",\"x\":\""#);
        format!(r#"{{"seq":1,"body":{{"name":"{fields}{text}{fields}"}},"message":"{fields}","type":"response","request_seq":{own},"success":true}}"#)
    }),
    ("texts that end with a backslash", |own, other, text| {
        format!(r#"{{"body":"{text}\\","message":"\\\",\"request_seq\":{other},\\","type":"response","request_seq":{own},"success":true,"seq":1}}"#)
    }),
    ("brackets inside of texts", |own, other, text| {
        format!(r#"{{"message":"}}]}}{{[","body":{{"a":"]}}}}","request_seq":{other},"b":"{text}"}},"type":"response","request_seq":{own},"seq":1}}"#)
    }),
    ("nested values with the names of the fields", |own, other, text| {
        let nested = format!(r#"{{"request_seq":{other},"type":"event","event":"output","list":[[{{"request_seq":{other},"type":"event"}}]]}}"#);
        format!(r#"{{"body":[{nested},"{text}",{nested}],"type":"response","request_seq":{own},"more":{nested},"success":true,"seq":1}}"#)
    }),
    ("the names of the fields as values", |own, _, text| {
        format!(r#"{{"command":"request_seq","message":"type","body":["event","{text}","type"],"type":"response","request_seq":{own},"seq":1}}"#)
    }),
    ("a refusal in very many words", |own, _, text| {
        format!(r#"{{"seq":1,"type":"response","request_seq":{own},"success":false,"command":"threads","message":"{text}"}}"#)
    }),
    ("many short members", |own, _, text| {
        let member = r#"{"id":1,"name":"a"},"#;
        let members = member.repeat(text.len() / member.len() + 1);
        format!(r#"{{"seq":1,"type":"response","body":{{"threads":[{members}{{"id":2,"name":"b"}}]}},"request_seq":{own},"success":true}}"#)
    }),
    ("characters of several bytes", |own, _, text| {
        // Letters of two, four and three bytes, so that a piece can end inside of one.
        let letter = "\u{E9}\u{1D11E}\u{20AC}";
        let letters = letter.repeat(text.len() / letter.len() + 1);
        format!(r#"{{"body":{{"{letter}":"{letters}"}},"type":"response","request_seq":{own},"success":true,"seq":1}}"#)
    }),
];

/// Very long events, of which one looks like the answer to the request that waits inside of a text and one inside of a nested value.
const LONG_EVENTS: [(&str, LongMessage); 4] = [
    ("the fields in the usual order", |_, text| usual_long_event(text)),
    ("the kind and the name behind the long text", |_, text| {
        format!(r#"{{"body":{{"category":"stdout","output":"{text}"}},"event":"output","type":"event","seq":1}}"#)
    }),
    ("a text that looks like an answer", |waiting, text| {
        let fields = format!(r#"\"}},\"type\":\"response\",\"request_seq\":{waiting},\"x\":{{\"y\":\""#);
        format!(r#"{{"seq":1,"body":{{"category":"stdout","output":"{fields}{text}{fields}"}},"type":"event","event":"output"}}"#)
    }),
    ("a nested answer", |waiting, text| {
        let nested = format!(r#"{{"type":"response","request_seq":{waiting},"success":true}}"#);
        format!(r#"{{"seq":1,"body":{{"category":"stdout","output":"{text}","data":{nested}}},"type":"event","event":"output"}}"#)
    }),
];

/// Very long messages whose kind, or whose request, cannot be told from their top level.
const LONG_MESSAGES_OF_NO_KIND: [(&str, LongMessage); 10] = [
    ("no type", |waiting, text| format!(r#"{{"seq":1,"request_seq":{waiting},"success":true,"command":"threads","body":"{text}"}}"#)),
    ("a type that the protocol does not have", |waiting, text| format!(r#"{{"seq":1,"type":"greeting","request_seq":{waiting},"body":"{text}"}}"#)),
    ("a type that is no text", |waiting, text| format!(r#"{{"seq":1,"type":7,"request_seq":{waiting},"body":"{text}"}}"#)),
    ("a type inside of the body only", |waiting, text| format!(r#"{{"seq":1,"request_seq":{waiting},"body":{{"type":"response","name":"{text}"}}}}"#)),
    ("an answer without a number", |_, text| format!(r#"{{"seq":1,"type":"response","success":true,"body":"{text}"}}"#)),
    ("an answer with its number inside of the body only", |waiting, text| {
        format!(r#"{{"seq":1,"type":"response","body":{{"request_seq":{waiting},"name":"{text}"}}}}"#)
    }),
    ("an answer whose number is a text", |waiting, text| format!(r#"{{"seq":1,"type":"response","request_seq":"{waiting}","body":"{text}"}}"#)),
    ("an answer whose number is negative", |waiting, text| format!(r#"{{"seq":1,"type":"response","request_seq":-{waiting},"body":"{text}"}}"#)),
    ("a list", |waiting, text| format!(r#"["type","response","request_seq",{waiting},"{text}"]"#)),
    ("no JSON", |_, text| text.to_owned()),
];

/// A reader that has nothing to read and tells how much memory the process uses when it is reached.
struct MemoryProbe(mpsc::Sender<Option<u64>>);

impl Read for MemoryProbe {
    fn read(&mut self, _buffer: &mut [u8]) -> io::Result<usize> {
        let usage = ProcessMeter::open(process::id())?.read()?;
        self.0.send(usage.map(|used| used.private_bytes)).map_err(io::Error::other)?;
        Ok(0)
    }
}

/// A reader that has nothing to read and ends only when the test lets go of the sender.
struct OpenEnd(mpsc::Receiver<()>);

impl Read for OpenEnd {
    fn read(&mut self, _buffer: &mut [u8]) -> io::Result<usize> {
        // Nothing is ever sent, so the wait ends with the test.
        while self.0.recv().is_ok() {}
        Ok(0)
    }
}

/// Returns the answer to the request `sequence` with one thread whose name is `text`, with its fields in the order in which debuggers write them.
fn usual_long_answer(sequence: u64, text: &str) -> String {
    format!(r#"{{"seq":1,"type":"response","request_seq":{sequence},"success":true,"command":"threads","body":{{"threads":[{{"id":1,"name":"{text}"}}]}}}}"#)
}

/// Returns the event that the program wrote `text`, with its fields in the order in which debuggers write them.
fn usual_long_event(text: &str) -> String {
    format!(r#"{{"seq":1,"type":"event","event":"output","body":{{"category":"stdout","output":"{text}"}}}}"#)
}

/// Returns how a request ends whose answer is the very long `body`: with an error that tells the length of the answer and the limit.
fn too_long(body: &str) -> Option<Result<AdapterResponse, DebugAdapterError>> {
    let length = u64::try_from(body.len()).ok()?;
    Some(Err(DebugAdapterError::MessageTooLarge { length, maximum: MAXIMUM_MESSAGE_LENGTH }))
}

/// Returns the length of the longest text of the program among what `events` report before the program writes `last`, and whether the debugger stopped before
/// that. Without a text the length is zero.
fn told_before(fake_adapter: &FakeDebugAdapter, events: &Receiver<DebugAdapterEvent>, last: &str) -> (usize, bool) {
    let mut longest = 0;
    while let Some(event) = fake_adapter.next_event(events) {
        if let DebugAdapterEvent::AdapterStopped { .. } = event {
            return (longest, true);
        }
        if let DebugAdapterEvent::Output { text, .. } = event {
            if text == last {
                return (longest, false);
            }
            longest = longest.max(text.len());
        }
    }
    (longest, true)
}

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
        ("a message of more than 1 GiB", b"Content-Length: 1073741825\r\n\r\n"),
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
        ("one byte more than 1 GiB, of which none has come", |_| framed(&format!("Content-Length: {}", ONE_GIB.saturating_add(1)), b"")),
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

/// Covers DEBUGRUN-026: only a message of more than 16 MiB is not kept, so one of exactly 16 MiB is a message like any other. The client reads all of it,
/// reports it, and goes on with the debugger.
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

/// Covers DEBUGRUN-026: an answer of more than 16 MiB fails its own request with the reason that it was too long, wherever its fields stand and whatever its
/// texts and nested values look like. The request that was made before it still waits and gets its own answer, and nothing is reported.
#[test]
fn request_when_its_answer_is_too_long_should_fail_with_the_reason_and_leave_the_other_request_waiting() {
    // Arrange
    let text = "a".repeat(LONG_TEXT_LENGTH);

    for (case, written_as) in LONG_ANSWERS {
        let fake_adapter = FakeDebugAdapter::default();
        let client = fake_adapter.client();
        let events = client.events();
        let other = client.request(AdapterRequest::Threads);
        let own = client.request(AdapterRequest::Threads);
        let mut process = fake_adapter.next_start().expect("the client starts the debugger");
        let (other_sequence, _) = process.receive_request().expect("the client writes the first request");
        let (own_sequence, _) = process.receive_request().expect("the client writes the second request");
        let body = written_as(own_sequence, other_sequence, &text);

        // Act
        let written = process.send_bytes(&well_framed(body.as_bytes()));
        let answered = process.send_message(&threads_response(other_sequence, 1, "main"));

        // Assert
        assert_eq!(fake_adapter.wait_for(own), too_long(&body), "case: {case}, written: {written:?}");
        assert_eq!(fake_adapter.wait_for(other), Some(Ok(threads_answer(1, "main"))), "case: {case}, answered: {answered:?}");
        assert_eq!(events.try_recv(), Err(TryRecvError::Empty), "case: {case}: something was reported although nothing happened");
    }
}

/// Covers DEBUGRUN-026: an event of more than 16 MiB is left out, wherever its fields stand and also when something in it looks like the answer to the request
/// that waits. What the debugger reports after it arrives, and the request gets its own answer.
#[test]
fn events_when_an_event_is_too_long_should_leave_it_out_and_go_on() {
    // Arrange
    let text = "a".repeat(LONG_TEXT_LENGTH);

    for (case, written_as) in LONG_EVENTS {
        let fake_adapter = FakeDebugAdapter::default();
        let client = fake_adapter.client();
        let events = client.events();
        let pending = client.request(AdapterRequest::Threads);
        let mut process = fake_adapter.next_start().expect("the client starts the debugger");
        let (sequence, _) = process.receive_request().expect("the client writes the request");
        let body = written_as(sequence, &text);

        // Act
        let written = process.send_bytes(&well_framed(body.as_bytes()));
        let reported = process.send_event("output", &json!({"category": "stdout", "output": "after"}));

        // Assert
        let (longest_text, has_stopped) = told_before(&fake_adapter, &events, "after");
        assert!(!has_stopped, "case: {case}: the debugger was stopped, written: {written:?}, reported: {reported:?}");
        assert!(longest_text < SIXTEEN_MIB, "case: {case}: the text of the event was kept");
        let answered = process.send_message(&threads_response(sequence, 1, "main"));
        assert_eq!(fake_adapter.wait_for(pending), Some(Ok(threads_answer(1, "main"))), "case: {case}, answered: {answered:?}");
    }
}

/// Covers DEBUGRUN-026: several very long messages after each other are each read past to their end, so each request fails by itself, and what comes behind
/// them is read as before.
#[test]
fn request_when_several_messages_after_each_other_are_too_long_should_fail_each_and_go_on() {
    // Arrange
    let text = "a".repeat(LONG_TEXT_LENGTH);
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let [first, second, third] = [(); 3].map(|()| client.request(AdapterRequest::Threads));
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let [first_sequence, second_sequence, third_sequence] =
        [(); 3].map(|()| process.receive_request().map(|(sequence, _)| sequence).expect("the client writes each request"));
    let (first_body, second_body) = (usual_long_answer(first_sequence, &text), usual_long_answer(second_sequence, &text));
    let bytes = [&second_body, &usual_long_event(&text), &first_body].map(|body| well_framed(body.as_bytes())).concat();

    // Act
    let written = process.send_bytes(&bytes);
    let answered = process.send_message(&threads_response(third_sequence, 1, "main"));

    // Assert
    assert_eq!(fake_adapter.wait_for(first), too_long(&first_body), "written: {written:?}");
    assert_eq!(fake_adapter.wait_for(second), too_long(&second_body));
    assert_eq!(fake_adapter.wait_for(third), Some(Ok(threads_answer(1, "main"))), "answered: {answered:?}");
    let next = client.request(AdapterRequest::Threads);
    let (next_sequence, _) = process.receive_request().expect("the client goes on");
    process.send_message(&threads_response(next_sequence, 2, "worker")).expect("the client reads");
    assert_eq!(fake_adapter.wait_for(next), Some(Ok(threads_answer(2, "worker"))));
}

/// Covers DEBUGRUN-026 and DEBUGRUN-027: a very long answer to a request that does not wait, because it was cancelled or never made, is dropped as a short one
/// is. The next request gets its own answer, and nothing is reported.
#[test]
fn request_when_an_answer_that_nothing_waits_for_is_too_long_should_drop_it() {
    // Arrange
    let text = "a".repeat(LONG_TEXT_LENGTH);
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let events = client.events();
    let cancelled = client.request(AdapterRequest::Threads);
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let (cancelled_sequence, _) = process.receive_request().expect("the client writes the request");
    drop(cancelled);
    let cancellation = process.receive_request().map(|(_, request)| request);
    let bytes = [cancelled_sequence, 1_000_000].map(|sequence| well_framed(usual_long_answer(sequence, &text).as_bytes())).concat();

    // Act
    let written = process.send_bytes(&bytes);
    let next = client.request(AdapterRequest::Threads);
    let answered = process.receive_request().map(|(sequence, _)| process.send_message(&threads_response(sequence, 1, "main")).is_ok());

    // Assert
    assert_eq!(cancellation, Some(AdapterRequest::Cancel { request_id: cancelled_sequence }));
    assert_eq!(fake_adapter.wait_for(next), Some(Ok(threads_answer(1, "main"))), "written: {written:?}, answered: {answered:?}");
    assert_eq!(events.try_recv(), Err(TryRecvError::Empty), "something was reported although nothing happened");
}

/// Covers DEBUGRUN-026: a very long message whose kind cannot be told, or an answer that does not tell whose it is, is the debugger breaking down. What only
/// a text or a nested value of it says does not count.
#[test]
fn request_when_the_kind_of_a_message_that_is_too_long_cannot_be_told_should_stop_the_debugger() {
    // Arrange
    let text = "a".repeat(LONG_TEXT_LENGTH);

    for (case, written_as) in LONG_MESSAGES_OF_NO_KIND {
        let fake_adapter = FakeDebugAdapter::default();
        let client = fake_adapter.client();
        let events = client.events();
        let pending = client.request(AdapterRequest::Threads);
        let mut process = fake_adapter.next_start().expect("the client starts the debugger");
        let (sequence, _) = process.receive_request().expect("the client writes the request");

        // Act
        let written = process.send_bytes(&well_framed(written_as(sequence, &text).as_bytes()));

        // Assert
        let answer = fake_adapter.wait_for(pending);
        assert!(matches!(answer, Some(Err(DebugAdapterError::AdapterStopped { .. }))), "case: {case}, unexpected answer: {answer:?}, written: {written:?}");
        let event = fake_adapter.next_event(&events);
        assert!(matches!(event, Some(DebugAdapterEvent::AdapterStopped { .. })), "case: {case}, unexpected event: {event:?}");
        assert!(process.wait_until_closed(), "case: {case}: the connection to the debugger is still open");
    }
}

/// Covers DEBUGRUN-026: a message with an announced length of exactly 1 GiB is still read past: the client takes far more of it than a pipe holds. When the
/// debugger ends in the middle of it, the request fails with the debugger.
#[test]
fn request_when_the_debugger_exits_in_the_middle_of_a_message_of_1_gib_should_have_read_so_far_and_fail() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let events = client.events();
    let pending = client.request(AdapterRequest::Threads);
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let (sequence, _) = process.receive_request().expect("the client writes the request");
    let beginning = format!(r#"{{"seq":1,"type":"response","request_seq":{sequence},"body":"{}"#, "a".repeat(2 * SIXTEEN_MIB));

    // Act
    let written = process.send_bytes(&framed(&format!("Content-Length: {ONE_GIB}"), beginning.as_bytes()));
    process.exit();

    // Assert
    assert!(written.is_ok(), "the client did not read on: {written:?}");
    let answer = fake_adapter.wait_for(pending);
    assert!(matches!(answer, Some(Err(DebugAdapterError::AdapterStopped { .. }))), "unexpected answer: {answer:?}");
    assert!(matches!(fake_adapter.next_event(&events), Some(DebugAdapterEvent::AdapterStopped { .. })));
}

/// Covers DEBUGRUN-026: while the bytes of a very long answer arrive, the debugger counts as answering, so neither its request nor another one that waits runs
/// out of time, however long all of it takes. The debugger of this test writes for twice the limit.
#[test]
fn request_when_an_answer_that_is_too_long_arrives_slowly_should_not_run_out_of_time() {
    // Arrange
    let text = "a".repeat(LONG_TEXT_LENGTH);
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client_with_time_limit(SLOW_ARRIVAL_TIME_LIMIT);
    let [own, other] = [(); 2].map(|()| client.request(AdapterRequest::Threads));
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let [own_sequence, other_sequence] = [(); 2].map(|()| process.receive_request().map(|(sequence, _)| sequence).expect("the client writes each request"));
    let body = usual_long_answer(own_sequence, &text);
    let bytes = well_framed(body.as_bytes());
    let mut rest = bytes.as_slice();

    // Act
    let begin = Instant::now();
    let mut written = Ok(());
    while written.is_ok() && begin.elapsed() < SLOW_ARRIVAL_TIME_LIMIT * 2 {
        let (piece, behind) = rest.split_at(rest.len().min(1_024));
        written = process.send_bytes(piece);
        rest = behind;
        thread::park_timeout(Duration::from_millis(10));
    }
    let completed = written.and_then(|()| process.send_bytes(rest)).and_then(|()| process.send_message(&threads_response(other_sequence, 1, "main")));

    // Assert
    assert_eq!(fake_adapter.wait_for(own), too_long(&body), "written: {completed:?}");
    assert_eq!(fake_adapter.wait_for(other), Some(Ok(threads_answer(1, "main"))));
}

/// Covers DEBUGRUN-026: a debugger that stops in the middle of a very long answer without ending does not answer any more, so the limit runs out and the
/// debugger is stopped.
#[test]
fn request_when_an_answer_that_is_too_long_stops_arriving_should_run_out_of_time() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client_with_time_limit(SHORT_TIME_LIMIT);
    let pending = client.request(AdapterRequest::Threads);
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let beginning = format!(r#"{{"seq":1,"type":"response","request_seq":{},"body":"aaa"#, pending.sequence());

    // Act
    let written = process.send_bytes(&framed(&format!("Content-Length: {LONG_TEXT_LENGTH}"), beginning.as_bytes()));

    // Assert
    let answer = fake_adapter.wait_for(pending);
    assert!(matches!(answer, Some(Err(DebugAdapterError::AdapterStopped { .. }))), "unexpected answer: {answer:?}, written: {written:?}");
    assert!(process.wait_until_closed(), "the connection to the debugger is still open");
}

/// Covers DEBUGRUN-026: a very long message is read past in pieces, so the memory of the process does not grow with its length. The debugger of this test makes
/// the text while it is read, so that the text is nowhere unless the client keeps it, and measures the memory before its first and behind its last letter.
#[test]
fn request_when_its_answer_is_too_long_should_not_keep_the_answer_in_memory() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let (tell_sequence, sequences) = mpsc::channel::<u64>();
    let (tell_memory, memory) = mpsc::channel();
    let (keep_open, is_over) = mpsc::channel();
    let connect = move || {
        let sequence = sequences.recv().map_err(|error| DebugAdapterError::StartFailed { reason: error.to_string() })?;
        let (before, behind) = (format!(r#"{{"seq":1,"type":"response","request_seq":{sequence},"success":true,"body":""#), r#""}"#);
        let length = u64::try_from(before.len() + behind.len()).map_or(u64::MAX, |around| around.saturating_add(MEASURED_TEXT_LENGTH));
        let message = Cursor::new(format!("Content-Length: {length}\r\n\r\n{before}"))
            .chain(MemoryProbe(tell_memory.clone()))
            .chain(io::repeat(b'a').take(MEASURED_TEXT_LENGTH))
            .chain(MemoryProbe(tell_memory))
            .chain(behind.as_bytes())
            .chain(OpenEnd(is_over));
        Ok(AdapterConnection { reader: Box::new(BufReader::new(message)), writer: Box::new(io::sink()), process: None })
    };
    let client = DebugAdapterClient::with_connection(connect, ANSWER_TIME_LIMIT);
    let pending = client.request(AdapterRequest::Threads);

    // Act
    tell_sequence.send(pending.sequence()).expect("the client starts the debugger");
    let answer = fake_adapter.wait_for(pending);

    // Assert
    assert!(matches!(answer, Some(Err(DebugAdapterError::MessageTooLarge { .. }))), "unexpected answer: {answer:?}");
    let measured: Vec<Option<u64>> = memory.try_iter().collect();
    let growth = if let [Some(before), Some(behind)] = measured.as_slice() { Some(behind.saturating_sub(*before)) } else { None };
    assert!(growth.is_some_and(|bytes| bytes < MEASURED_TEXT_LENGTH / 2), "the memory grew by {growth:?} bytes, measured: {measured:?}");
    drop(keep_open);
}

#[test]
fn request_when_a_text_to_evaluate_can_end_the_debugger_should_be_refused_without_being_sent() {
    // Arrange
    let evaluate = |text: &str| AdapterRequest::evaluate(text.to_owned(), CallFrameId::new(1));
    let set =
        |target: &str, value: &str| AdapterRequest::SetExpression { expression: target.to_owned(), value: value.to_owned(), frame_id: CallFrameId::new(1) };
    let source = SourceFile { name: "Cart.cs".to_owned(), path: "shop/Cart.cs".to_owned() };
    let breakpoints = vec![BreakpointLine { line: 1, condition: None }, BreakpointLine { line: 2, condition: Some("wombat == 😀".to_owned()) }];
    let cases = [
        ("an emoji", evaluate("wombat + 😀"), "evaluate"),
        ("half of an emoji", evaluate("wombat + \"\\ud83d\""), "evaluate"),
        ("many brackets", evaluate(&"(".repeat(2_000)), "evaluate"),
        ("a very long name", evaluate(&"a".repeat(1_000_000)), "evaluate"),
        ("a condition", AdapterRequest::SetBreakpoints { source, breakpoints }, "setBreakpoints"),
        ("what is set", set("wombat😀", "1"), "setExpression"),
        ("a new value", set("wombat", "1 + 😀"), "setExpression"),
        ("a new value with many brackets", set("wombat", &"(".repeat(2_000)), "setExpression"),
    ];
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    // A request whose answer nobody waits for any more would be cancelled at the debugger.
    let mut markers = Vec::new();

    for (case, request, expected_command) in cases {
        // Act
        let pending = client.request(request);

        // Assert
        let marker = client.request(AdapterRequest::Threads);
        assert_eq!(process.receive_request(), Some((marker.sequence(), AdapterRequest::Threads)), "case: {case}");
        markers.push(marker);
        let result = fake_adapter.wait_for(pending);
        let Some(Err(DebugAdapterError::RequestRefused { command, message })) = result else { panic!("case: {case}, result: {result:?}") };
        assert_eq!(command, expected_command, "case: {case}");
        assert!(message.starts_with("Not sent to the debugger") && !message.contains("wombat") && message.len() < 300, "case: {case}, message: {message}");
    }
}
