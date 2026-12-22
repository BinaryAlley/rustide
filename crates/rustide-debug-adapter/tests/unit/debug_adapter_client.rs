//! Unit tests for [`DebugAdapterClient`].

use std::{
    io::{BufReader, Read},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};

use async_channel::TryRecvError;
use rustide_platform::ProcessTree;
use serde_json::json;

use crate::{
    ANSWER_TIME_LIMIT, AdapterConnection, AdapterRequest, AdapterResponse, DebugAdapterClient, DebugAdapterError, DebugAdapterEvent, DebugAdapterLaunchOptions,
    DebuggedThread, DebuggedThreadId, PauseReason,
    adapter_connection::end_adapter,
    fixtures::{FakeDebugAdapter, ReceivedMessage},
};

/// A time limit for answers that is over almost at once. A test gives it only to requests that are never answered: no answer has to be faster than it, so
/// that the tests hold on a slow or busy machine as well.
const SHORT_TIME_LIMIT: Duration = Duration::from_millis(20);

/// What a test sees of the program that [`waiting_program`] starts.
#[derive(Debug, Default)]
struct ProgramSigns {
    /// Whether the program was started.
    is_started: AtomicBool,
    /// Whether the program's error stream has ended, which it does when the program is gone and not before.
    has_ended: AtomicBool,
}

/// Starts the program `sort` as a debugger, with nothing to sort: it waits for the end of its input, which the client keeps open, so it never answers and
/// lives until the client ends it. Every system these tests run on has such a program. What happens to it, `signs` tell.
fn waiting_program(signs: &Arc<ProgramSigns>) -> Result<AdapterConnection, DebugAdapterError> {
    let start_failed = |reason: &dyn ToString| DebugAdapterError::StartFailed { reason: reason.to_string() };
    let mut command = Command::new("sort");
    command.stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped());
    let (process, streams) = ProcessTree::spawn(&mut command).map_err(|error| start_failed(&error))?;
    signs.is_started.store(true, Ordering::SeqCst);
    let (Some(stdin), Some(stdout), Some(mut stderr)) = (streams.stdin, streams.stdout, streams.stderr) else {
        end_adapter(Some(&process));
        return Err(start_failed(&"the program's streams are not piped"));
    };
    let watched_signs = Arc::clone(signs);
    let watched = thread::Builder::new().name("waiting program's end".to_owned()).spawn(move || {
        // The read ends, with an error or without one, when nobody can write to the stream any more.
        if let Err(error) = stderr.read_to_end(&mut Vec::new()) {
            tracing::debug!(%error, "the program's error stream broke");
        }
        watched_signs.has_ended.store(true, Ordering::SeqCst);
    });
    if let Err(error) = watched {
        end_adapter(Some(&process));
        return Err(start_failed(&error));
    }
    Ok(AdapterConnection { reader: Box::new(BufReader::new(stdout)), writer: Box::new(stdin), process: Some(process) })
}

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

/// Covers DEBUGRUN-029 with a debugger that is a real process: the client does not say that the debugger is gone while it runs. Once the debugger is
/// stopped, the client waits for the process that it ended and says so then, and by then the process has closed its streams.
#[test]
fn stop_when_the_debugger_is_a_process_should_wait_until_it_is_gone_and_say_so_then() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let signs = Arc::new(ProgramSigns::default());
    let started_signs = Arc::clone(&signs);
    let client = DebugAdapterClient::with_connection(move || waiting_program(&started_signs), ANSWER_TIME_LIMIT);
    let is_started = fake_adapter.wait_until(|| signs.is_started.load(Ordering::SeqCst));
    let is_gone_while_it_runs = client.is_debugger_gone();

    // Act
    client.stop();
    let is_gone = fake_adapter.wait_until(|| client.is_debugger_gone());

    // Assert
    assert!(is_started, "the program is started");
    assert!(!is_gone_while_it_runs, "a debugger that runs is not gone");
    assert!(is_gone, "the client waits for the process that it ended");
    assert!(fake_adapter.wait_until(|| signs.has_ended.load(Ordering::SeqCst)), "a process that is gone has closed its streams");
}

/// Covers DEBUGRUN-029: a debugger that is stopped while it is still being started is ended when it comes, and the client says that it is gone only
/// then, not while a process may still come.
#[test]
fn stop_when_the_debugger_is_still_being_started_should_end_it_when_it_comes_and_wait_until_it_is_gone() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let signs = Arc::new(ProgramSigns::default());
    let started_signs = Arc::clone(&signs);
    let (let_start, may_start) = mpsc::channel::<()>();
    let connect = move || {
        may_start.recv().map_err(|error| DebugAdapterError::StartFailed { reason: error.to_string() })?;
        waiting_program(&started_signs)
    };
    let client = DebugAdapterClient::with_connection(connect, ANSWER_TIME_LIMIT);

    // Act
    client.stop();
    let is_gone_before_it_came = client.is_debugger_gone();
    let is_let_start = let_start.send(()).is_ok();
    let is_gone = fake_adapter.wait_until(|| client.is_debugger_gone());

    // Assert
    assert!(!is_gone_before_it_came, "the debugger's process may still come");
    assert!(is_let_start && signs.is_started.load(Ordering::SeqCst), "the program was started after the stop");
    assert!(is_gone, "the client waits for the process that it ended");
    assert!(fake_adapter.wait_until(|| signs.has_ended.load(Ordering::SeqCst)), "a process that is gone has closed its streams");
}

/// Covers DEBUGRUN-029: a debugger whose process ends by itself is waited for as well. The program here ends at once, as one that is no debugger.
#[test]
fn is_debugger_gone_when_the_debuggers_process_ended_by_itself_should_say_gone() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = DebugAdapterClient::start(DebugAdapterLaunchOptions::new(PathBuf::from("whoami")));
    let events = client.events();

    // Act
    let stopped = fake_adapter.next_event(&events);
    let is_gone = fake_adapter.wait_until(|| client.is_debugger_gone());

    // Assert
    assert!(matches!(stopped, Some(DebugAdapterEvent::AdapterStopped { .. })), "unexpected event: {stopped:?}");
    assert!(is_gone, "the client waits for the process that ended");
}

/// Covers DEBUGRUN-029 for a debugger that is no process, as that of most tests: nothing is left of it once it stopped, and it is not gone before.
#[test]
fn is_debugger_gone_when_the_debugger_is_no_process_should_say_gone_once_it_stopped() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let process = fake_adapter.next_start();
    let is_gone_while_it_runs = client.is_debugger_gone();

    // Act
    client.stop();
    let is_gone = fake_adapter.wait_until(|| client.is_debugger_gone());

    // Assert
    assert!(process.is_some(), "the client starts the debugger");
    assert!(!is_gone_while_it_runs, "a debugger that runs is not gone");
    assert!(is_gone);
}

/// Covers DEBUGRUN-029: nothing is left of a debugger that could not be started.
#[test]
fn is_debugger_gone_when_the_debugger_cannot_be_started_should_say_gone() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    fake_adapter.fail_next_start();
    let client = fake_adapter.client();

    // Act
    let is_gone = fake_adapter.wait_until(|| client.is_debugger_gone());

    // Assert
    assert!(is_gone);
}
