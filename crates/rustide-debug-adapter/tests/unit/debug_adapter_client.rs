//! Unit tests for [`DebugAdapterClient`].

use std::{path::Path, time::Duration};

use async_channel::TryRecvError;
use serde_json::json;

use crate::{
    AdapterRequest, AdapterResponse, DebugAdapterClient, DebugAdapterError, DebugAdapterEvent, DebugAdapterLaunchOptions, DebuggedThread, DebuggedThreadId,
    PauseReason,
    fixtures::{FakeDebugAdapter, ReceivedMessage},
};

/// A time limit for answers that is over almost at once. A test gives it only to requests that are never answered: no answer has to be faster than it, so
/// that the tests hold on a slow or busy machine as well.
const SHORT_TIME_LIMIT: Duration = Duration::from_millis(20);

#[test]
fn request_when_the_debugger_answers_should_return_the_response() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();

    // Act
    let pending = client.request(AdapterRequest::Threads);

    // Assert
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let (sequence, request) = process.receive_request().expect("the client writes the request");
    assert_eq!(request, AdapterRequest::Threads);
    assert_eq!(pending.sequence(), sequence);
    process.respond(sequence, "threads", &json!({"threads": [{"id": 1, "name": "Main Thread"}]})).expect("the client reads");
    let threads = vec![DebuggedThread { id: DebuggedThreadId::new(1), name: "Main Thread".to_owned() }];
    assert_eq!(fake_adapter.wait_for(pending), Some(Ok(AdapterResponse::Threads(threads))));
}

#[test]
fn request_when_called_twice_should_give_the_later_request_a_higher_sequence_number() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let first = client.request(AdapterRequest::initialize());

    // Act
    let second = client.request(AdapterRequest::ConfigurationDone);

    // Assert
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let received = [process.receive_request(), process.receive_request()];
    assert!(second.sequence() > first.sequence());
    assert_eq!(received, [Some((first.sequence(), AdapterRequest::initialize())), Some((second.sequence(), AdapterRequest::ConfigurationDone))]);
}

#[test]
fn request_when_the_debugger_refuses_should_return_request_refused_and_keep_the_session() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let events = client.events();
    let pending = client.request(AdapterRequest::Pause { thread_id: DebuggedThreadId::new(3) });
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let (sequence, _) = process.receive_request().expect("the client writes the request");

    // Act
    process.refuse(sequence, "pause", "Failed command 'pause' : 0x80004005").expect("the client reads");

    // Assert
    let refused = DebugAdapterError::RequestRefused { command: "pause".to_owned(), message: "Failed command 'pause' : 0x80004005".to_owned() };
    assert_eq!(fake_adapter.wait_for(pending), Some(Err(refused)));
    let next = client.request(AdapterRequest::Threads);
    let (next_sequence, _) = process.receive_request().expect("the session goes on after a refusal");
    process.respond(next_sequence, "threads", &json!({"threads": []})).expect("the client reads");
    assert_eq!(fake_adapter.wait_for(next), Some(Ok(AdapterResponse::Threads(Vec::new()))));
    assert_eq!(events.try_recv(), Err(TryRecvError::Empty));
}

#[test]
fn request_when_the_debugger_cannot_be_started_should_fail_and_report_the_stop() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    fake_adapter.fail_next_start();
    let client = fake_adapter.client();
    let events = client.events();

    // Act
    let pending = client.request(AdapterRequest::initialize());

    // Assert
    let answer = fake_adapter.wait_for(pending);
    assert!(matches!(answer, Some(Err(DebugAdapterError::AdapterStopped { .. }))), "unexpected answer: {answer:?}");
    let event = fake_adapter.next_event(&events);
    assert!(matches!(event, Some(DebugAdapterEvent::AdapterStopped { .. })), "unexpected event: {event:?}");
}

#[test]
fn request_when_the_debugger_exits_should_fail_every_waiting_request_and_every_later_one() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let events = client.events();
    let first = client.request(AdapterRequest::initialize());
    let second = client.request(AdapterRequest::Threads);
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let received = [process.receive_request().map(|(_, request)| request), process.receive_request().map(|(_, request)| request)];

    // Act
    process.exit();

    // Assert
    assert_eq!(received, [Some(AdapterRequest::initialize()), Some(AdapterRequest::Threads)]);
    let answers = [fake_adapter.wait_for(first), fake_adapter.wait_for(second)];
    assert!(answers.iter().all(|answer| matches!(answer, Some(Err(DebugAdapterError::AdapterStopped { .. })))), "unexpected answers: {answers:?}");
    let event = fake_adapter.next_event(&events);
    assert!(matches!(event, Some(DebugAdapterEvent::AdapterStopped { .. })), "unexpected event: {event:?}");
    let later = fake_adapter.wait_for(client.request(AdapterRequest::Threads));
    assert!(matches!(later, Some(Err(DebugAdapterError::AdapterStopped { .. }))), "unexpected answer: {later:?}");
    assert_eq!(events.try_recv(), Err(TryRecvError::Empty));
}

/// Covers DEBUGRUN-027.
#[test]
fn request_when_its_answer_is_dropped_should_cancel_it_and_drop_the_late_answer() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let events = client.events();
    let pending = client.request(AdapterRequest::Threads);
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let (sequence, _) = process.receive_request().expect("the client writes the request");

    // Act
    drop(pending);

    // Assert
    let cancellation = process.receive_request().map(|(_, request)| request);
    assert_eq!(cancellation, Some(AdapterRequest::Cancel { request_id: sequence }));
    process.respond(sequence, "threads", &json!({"threads": [{"id": 1, "name": "late"}]})).expect("the client reads");
    let next = client.request(AdapterRequest::ConfigurationDone);
    let (next_sequence, _) = process.receive_request().expect("the session goes on after a cancellation");
    process.respond(next_sequence, "configurationDone", &json!({})).expect("the client reads");
    assert_eq!(fake_adapter.wait_for(next), Some(Ok(AdapterResponse::Done)));
    assert_eq!(events.try_recv(), Err(TryRecvError::Empty));
}

/// Covers DEBUGRUN-026. The request is the only one and is never answered, so nothing has to be faster than the limit.
#[test]
fn request_when_no_answer_comes_in_time_should_stop_the_debugger_and_say_which_request() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client_with_time_limit(SHORT_TIME_LIMIT);
    let events = client.events();

    // Act
    let pending = client.request(AdapterRequest::Threads);

    // Assert
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let answer = fake_adapter.wait_for(pending);
    assert!(matches!(&answer, Some(Err(DebugAdapterError::AdapterStopped { reason })) if reason.contains("threads")), "unexpected answer: {answer:?}");
    let event = fake_adapter.next_event(&events);
    assert!(matches!(event, Some(DebugAdapterEvent::AdapterStopped { .. })), "unexpected event: {event:?}");
    assert!(process.wait_until_closed());
}

/// Covers DEBUGRUN-026. The limit is short only once the first answer is there, so that answer does not have to be faster than it.
#[test]
fn request_when_answered_in_time_should_not_stop_the_debugger_later() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let events = client.events();
    let first = client.request(AdapterRequest::Threads);
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let (sequence, _) = process.receive_request().expect("the client writes the request");
    process.respond(sequence, "threads", &json!({"threads": []})).expect("the client reads");
    let first_answer = fake_adapter.wait_for(first);
    client.set_answer_time_limit(SHORT_TIME_LIMIT);

    // Act
    let second = client.request(AdapterRequest::ConfigurationDone);

    // Assert
    let answer = fake_adapter.wait_for(second);
    assert_eq!(first_answer, Some(Ok(AdapterResponse::Threads(Vec::new()))));
    assert!(
        matches!(&answer, Some(Err(DebugAdapterError::AdapterStopped { reason })) if reason.contains("configurationDone")),
        "unexpected answer: {answer:?}"
    );
    assert!(matches!(fake_adapter.next_event(&events), Some(DebugAdapterEvent::AdapterStopped { .. })));
}

/// Covers DEBUGRUN-026: a limit that changes holds for the request that waits already, and the reason tells the limit that was not kept.
#[test]
fn set_answer_time_limit_when_a_request_waits_already_should_stop_the_debugger_for_that_request() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let pending = client.request(AdapterRequest::Threads);
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let received = process.receive_request().map(|(_, request)| request);

    // Act
    client.set_answer_time_limit(SHORT_TIME_LIMIT);

    // Assert
    let answer = fake_adapter.wait_for(pending);
    let limit = format!("{SHORT_TIME_LIMIT:?}");
    assert_eq!(received, Some(AdapterRequest::Threads));
    assert!(
        matches!(&answer, Some(Err(DebugAdapterError::AdapterStopped { reason })) if reason.contains("threads") && reason.contains(&limit)),
        "unexpected answer: {answer:?}"
    );
    assert!(process.wait_until_closed());
}

#[test]
fn events_when_the_debugger_reports_events_should_give_them_in_order_without_the_unused_ones() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let pending = client.request(AdapterRequest::initialize());
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    process.send_event("capabilities", &json!({"capabilities": {"supportsCancelRequest": true}})).expect("the client reads");
    process.send_event("initialized", &json!({})).expect("the client reads");
    process.send_event("stopped", &json!({"reason": "entry", "threadId": 9, "allThreadsStopped": true})).expect("the client reads");
    process.send_event("exited", &json!({"exitCode": 0})).expect("the client reads");

    // Act
    let events = client.events();

    // Assert
    let received = [fake_adapter.next_event(&events), fake_adapter.next_event(&events), fake_adapter.next_event(&events)];
    let paused = DebugAdapterEvent::Paused { reason: PauseReason::Entry, thread_id: Some(DebuggedThreadId::new(9)), text: None, are_all_threads_paused: true };
    assert_eq!(received, [Some(DebugAdapterEvent::Initialized), Some(paused), Some(DebugAdapterEvent::Exited { exit_code: 0 })]);
    drop(pending);
}

#[test]
fn request_when_the_debugger_asks_something_of_the_client_should_refuse_it() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();

    // Act
    let pending = client.request(AdapterRequest::initialize());

    // Assert
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let first = process.receive();
    process.send_message(&json!({"type": "request", "command": "runInTerminal", "arguments": {"kind": "external"}})).expect("the client reads");
    let refusal = process.receive();
    assert!(matches!(first, Some(ReceivedMessage::Request { request: AdapterRequest::Initialize { .. }, .. })), "unexpected message: {first:?}");
    assert_eq!(refusal, Some(ReceivedMessage::Refusal { request_sequence: 1, command: "runInTerminal".to_owned() }));
    drop(pending);
}

#[test]
fn stop_when_called_should_close_the_connection_and_fail_what_waits_and_what_comes_later() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let events = client.events();
    let waiting = client.request(AdapterRequest::Threads);
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let received = process.receive_request().map(|(_, request)| request);

    // Act
    client.stop();

    // Assert
    assert_eq!(received, Some(AdapterRequest::Threads));
    assert!(process.wait_until_closed());
    let answers = [fake_adapter.wait_for(waiting), fake_adapter.wait_for(client.request(AdapterRequest::Threads))];
    assert!(answers.iter().all(|answer| matches!(answer, Some(Err(DebugAdapterError::AdapterStopped { .. })))), "unexpected answers: {answers:?}");
    assert!(matches!(fake_adapter.next_event(&events), Some(DebugAdapterEvent::AdapterStopped { .. })));
    assert_eq!(events.try_recv(), Err(TryRecvError::Empty));
}

#[test]
fn drop_when_the_last_clone_goes_should_close_the_connection() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let clone = client.clone();
    let pending = client.request(AdapterRequest::Threads);
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let received = process.receive_request().map(|(_, request)| request);
    drop(pending);
    drop(client);

    // Act
    drop(clone);

    // Assert
    assert_eq!(received, Some(AdapterRequest::Threads));
    assert!(process.wait_until_closed());
}

#[test]
fn start_when_the_debugger_is_not_installed_should_fail_requests_and_report_the_stop() {
    // Arrange
    let options = DebugAdapterLaunchOptions::new(Path::new("no-such-folder-for-a-debugger").join("netcoredbg"));
    let fake_adapter = FakeDebugAdapter::default();

    // Act
    let client = DebugAdapterClient::start(options);

    // Assert
    let events = client.events();
    let answer = fake_adapter.wait_for(client.request(AdapterRequest::initialize()));
    assert!(matches!(&answer, Some(Err(DebugAdapterError::AdapterStopped { reason })) if reason.contains("no-such-folder-for-a-debugger")), "{answer:?}");
    assert!(matches!(fake_adapter.next_event(&events), Some(DebugAdapterEvent::AdapterStopped { .. })));
}
