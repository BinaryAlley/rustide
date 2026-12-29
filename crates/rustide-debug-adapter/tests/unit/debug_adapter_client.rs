//! Unit tests for [`DebugAdapterClient`].

use std::{
    io::{self, BufReader, Read, Write},
    iter,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::{Duration, Instant},
};

use async_channel::TryRecvError;
use rustide_platform::ProcessTree;
use serde_json::{Value, json};

use crate::{
    ANSWER_TIME_LIMIT, AdapterConnection, AdapterRequest, AdapterResponse, DebugAdapterClient, DebugAdapterError, DebugAdapterEvent, DebugAdapterLaunchOptions,
    DebuggedThread, DebuggedThreadId, LeftOutEvent, MAXIMUM_MESSAGE_LENGTH, OutputCategory, PauseReason, START_TIME_LIMIT,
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

/// Returns a text that alone makes a message too long to be kept.
fn too_long_text() -> String {
    "a".repeat(usize::try_from(MAXIMUM_MESSAGE_LENGTH).unwrap_or(usize::MAX))
}

/// Returns what starts a debugger of `fake_adapter` once a word comes from the sender that is returned with it, and not before, as a start that takes long.
fn held_start(fake_adapter: &FakeDebugAdapter) -> (impl FnOnce() -> Result<AdapterConnection, DebugAdapterError> + Send + use<>, mpsc::Sender<()>) {
    let connector = fake_adapter.connector();
    let (let_start, may_start) = mpsc::channel::<()>();
    let connect = move || {
        may_start.recv().map_err(|error| DebugAdapterError::StartFailed { reason: error.to_string() })?;
        connector()
    };
    (connect, let_start)
}

/// The input of a debugger that takes nothing: a write to it does not end until the test drops the sender that belongs to `held`.
struct HeldWriter {
    /// Where the writer says that a write began.
    is_writing: mpsc::Sender<()>,
    /// What a write waits for.
    held: mpsc::Receiver<()>,
}

impl Write for HeldWriter {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        self.is_writing.send(()).map_err(io::Error::other)?;
        self.held.recv().map_err(io::Error::other)?;
        Err(io::Error::other("the debugger takes nothing"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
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

/// Covers DEBUGRUN-161: the debugger has let go of the program once it has answered so, and not when it refuses or is to end the program.
#[test]
fn has_let_program_go_when_the_debugger_has_answered_should_say_whether_it_detached() {
    for (should_end_program, is_taken, expected) in [(false, true, true), (false, false, false), (true, true, false)] {
        // Arrange
        let fake_adapter = FakeDebugAdapter::default();
        let client = fake_adapter.client();
        let pending = client.request(AdapterRequest::Disconnect { should_end_program });
        let mut process = fake_adapter.next_start().expect("the client starts the debugger");
        let (sequence, request) = process.receive_request().expect("the client writes the request");
        let before = client.has_let_program_go();

        // Act
        let answering = if is_taken { process.respond(sequence, request.command(), &json!({})) } else { process.refuse(sequence, request.command(), "no") };
        let answer = fake_adapter.wait_for(pending);

        // Assert
        assert!(answering.is_ok() && !before);
        assert_eq!(answer.map(|given| given.is_ok()), Some(is_taken));
        assert_eq!(client.has_let_program_go(), expected, "should end the program: {should_end_program}, taken: {is_taken}");
    }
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

/// Covers DEBUGRUN-027: a request that still waits is cancelled at once, before anything that is sent later, and whoever waits for it learns so. One that does
/// not wait any more is left alone, and its answer that comes all the same is dropped.
#[test]
fn cancel_when_the_request_still_waits_should_tell_the_debugger_before_what_is_sent_later() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let pending = client.request(AdapterRequest::Threads);
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let (sequence, _) = process.receive_request().expect("the client writes the request");

    // Act
    let has_cancelled = [client.cancel(sequence), client.cancel(sequence)];
    let next = client.request(AdapterRequest::ConfigurationDone);

    // Assert
    assert_eq!(has_cancelled, [true, false]);
    assert_eq!(fake_adapter.wait_for(pending), Some(Err(DebugAdapterError::RequestCancelled)));
    assert_eq!(process.receive_request().map(|(_, request)| request), Some(AdapterRequest::Cancel { request_id: sequence }));
    let (next_sequence, next_request) = process.receive_request().expect("the client writes the next request");
    assert_eq!((next_sequence, next_request), (next.sequence(), AdapterRequest::ConfigurationDone));
    process.respond(sequence, "threads", &json!({"threads": []})).expect("the client reads");
    process.respond(next_sequence, "configurationDone", &json!({})).expect("the client reads");
    assert_eq!(fake_adapter.wait_for(next), Some(Ok(AdapterResponse::Done)));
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

/// Covers DEBUGRUN-026: the time for an answer does not run while the debugger's process is still being started. Only once more than that time has passed is
/// the start let go on, and the limit is long again by then, so no answer has to be fast.
#[test]
fn request_when_the_start_takes_longer_than_the_time_for_an_answer_should_still_be_answered() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let (connect, let_start) = held_start(&fake_adapter);
    let client = DebugAdapterClient::with_connection(connect, SHORT_TIME_LIMIT);
    let events = client.events();

    // Act
    let pending = client.request(AdapterRequest::Threads);

    // Assert
    let asked = Instant::now();
    assert!(fake_adapter.wait_until(|| asked.elapsed() > SHORT_TIME_LIMIT * 5));
    assert_eq!(events.try_recv(), Err(TryRecvError::Empty), "the debugger was given up while it was being started");
    client.set_answer_time_limit(ANSWER_TIME_LIMIT);
    let_start.send(()).expect("the client still starts the debugger");
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let (sequence, _) = process.receive_request().expect("the client writes the request");
    process.respond(sequence, "threads", &json!({"threads": []})).expect("the client reads");
    assert_eq!(fake_adapter.wait_for(pending), Some(Ok(AdapterResponse::Threads(Vec::new()))));
}

/// Covers DEBUGRUN-026: a start that never ends is given up after a time of its own, with a reason that names the start and not the request that waits for
/// it. A debugger that comes after all is ended.
#[test]
fn set_start_time_limit_when_the_start_never_ends_should_give_it_up_and_say_that_it_did_not_start() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let (connect, let_start) = held_start(&fake_adapter);
    let client = DebugAdapterClient::with_connection(connect, ANSWER_TIME_LIMIT);
    let events = client.events();
    let pending = client.request(AdapterRequest::Threads);

    // Act
    client.set_start_time_limit(SHORT_TIME_LIMIT);

    // Assert
    let answer = fake_adapter.wait_for(pending);
    let limit = format!("{SHORT_TIME_LIMIT:?}");
    assert!(
        matches!(&answer, Some(Err(DebugAdapterError::AdapterStopped { reason }))
            if reason.contains("did not start") && reason.contains(&limit) && !reason.contains("threads")),
        "unexpected answer: {answer:?}"
    );
    assert!(matches!(fake_adapter.next_event(&events), Some(DebugAdapterEvent::AdapterStopped { .. })));
    assert!(!client.is_debugger_gone(), "the debugger's process may still come");
    let_start.send(()).expect("the start is still held");
    let mut late = fake_adapter.next_start().expect("the debugger comes after all");
    assert!(late.wait_until_closed(), "the debugger that came too late runs on");
    assert!(fake_adapter.wait_until(|| client.is_debugger_gone()));
}

/// Covers DEBUGRUN-026: while the debugger's process is still being started, the session can be ended at any moment. What waits fails at once with that
/// reason, although the start goes on, and the end is told once, also when the time for the start is over afterwards.
#[test]
fn stop_when_a_request_waits_for_the_start_should_fail_it_without_waiting_for_the_start() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let (connect, let_start) = held_start(&fake_adapter);
    let client = DebugAdapterClient::with_connection(connect, ANSWER_TIME_LIMIT);
    let events = client.events();
    let pending = client.request(AdapterRequest::Threads);

    // Act
    client.stop();

    // Assert
    let answer = fake_adapter.wait_for(pending);
    assert!(matches!(&answer, Some(Err(DebugAdapterError::AdapterStopped { reason })) if reason.contains("was ended")), "unexpected answer: {answer:?}");
    client.set_start_time_limit(SHORT_TIME_LIMIT);
    let_start.send(()).expect("the start is still held");
    let mut late = fake_adapter.next_start().expect("the debugger comes after all");
    assert!(late.wait_until_closed(), "the debugger that came after the stop runs on");
    assert!(matches!(fake_adapter.next_event(&events), Some(DebugAdapterEvent::AdapterStopped { .. })));
    assert_eq!(events.try_recv(), Err(TryRecvError::Empty));
}

/// Covers DEBUGRUN-026: the debugger works on one request after the other, so the time of a request begins anew when one that was written before it is
/// answered, and does not when one that was written after it is.
#[test]
fn request_when_another_one_is_answered_should_begin_anew_with_its_time_only_behind_that_one() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let deadline_of = |sequence: u64| client.state.lock().waiting.get(&sequence).map(|waiting| waiting.deadline);
    let first = client.request(AdapterRequest::Threads);
    let middle = client.request(AdapterRequest::Threads);
    let last = client.request(AdapterRequest::Threads);
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    // The client begins to write a request only after it has noted that the one before it is written.
    let received = [process.receive_request(), process.receive_request(), process.receive_request()];
    let before = [deadline_of(first.sequence()), deadline_of(middle.sequence())];

    // Act
    process.respond(last.sequence(), "threads", &json!({"threads": []})).expect("the client reads");
    let last_answer = fake_adapter.wait_for(last);
    let after_the_last = [deadline_of(first.sequence()), deadline_of(middle.sequence())];
    process.respond(first.sequence(), "threads", &json!({"threads": []})).expect("the client reads");
    let first_answer = fake_adapter.wait_for(first);
    let after_the_first = deadline_of(middle.sequence());

    // Assert
    let threads = Some(Ok(AdapterResponse::Threads(Vec::new())));
    assert!(received.iter().all(Option::is_some), "the client writes the requests: {received:?}");
    assert_eq!((last_answer, first_answer), (threads.clone(), threads));
    assert!(before.iter().all(Option::is_some), "both requests wait: {before:?}");
    assert_eq!(after_the_last, before, "a later request was answered");
    assert!(after_the_first > before[1], "the request that was worked on before is answered: {after_the_first:?} is not after {:?}", before[1]);
}

/// Covers DEBUGRUN-026 and DEBUGRUN-027: the debugger may still work on a request that was cancelled, so the time of those behind it begins anew when it has
/// answered that one after all, but only once.
#[test]
fn cancel_when_the_debugger_answers_all_the_same_should_begin_anew_once_with_the_time_of_later_requests() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let deadline_of = |sequence: u64| client.state.lock().waiting.get(&sequence).and_then(|waiting| waiting.deadline);
    let slow = client.request(AdapterRequest::Threads);
    let waiting = client.request(AdapterRequest::Threads);
    let markers = [client.request(AdapterRequest::Threads), client.request(AdapterRequest::Threads)];
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");

    // Act
    let has_cancelled = client.cancel(slow.sequence());

    // Assert
    let received: Vec<AdapterRequest> = (0..5).filter_map(|_| process.receive_request()).map(|(_, request)| request).collect();
    assert_eq!((has_cancelled, received.last()), (true, Some(&AdapterRequest::Cancel { request_id: slow.sequence() })));
    let mut deadlines = vec![deadline_of(waiting.sequence())];
    for marker in markers {
        process.respond(slow.sequence(), "threads", &json!({"threads": []})).expect("the client reads");
        // The client takes the answers in their order, so it has taken the late one once it has this one, which is of a later request than the one that waits.
        process.respond(marker.sequence(), "threads", &json!({"threads": []})).expect("the client reads");
        assert!(fake_adapter.wait_for(marker).is_some());
        deadlines.push(deadline_of(waiting.sequence()));
    }
    let [Some(before), Some(after_the_first), Some(after_the_second)] = deadlines.as_slice() else { panic!("the request does not wait: {deadlines:?}") };
    assert!(after_the_first > before, "the late answer did not count: {deadlines:?}");
    assert_eq!(after_the_second, after_the_first, "a second answer to the same request counted");
}

/// Covers DEBUGRUN-026 and DEBUGRUN-027: an answer that is too long counts as the answer to its cancelled request, so the time of those behind it begins anew
/// and nothing is kept of the request.
#[test]
fn cancel_when_the_late_answer_is_too_long_should_forget_the_request_and_begin_anew_with_the_time_of_later_ones() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let deadline_of = |sequence: u64| client.state.lock().waiting.get(&sequence).and_then(|waiting| waiting.deadline);
    let slow = client.request(AdapterRequest::Threads);
    let waiting = client.request(AdapterRequest::Threads);
    let marker = client.request(AdapterRequest::Threads);
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let has_cancelled = client.cancel(slow.sequence());
    let received = (0..4).filter_map(|_| process.receive_request()).count();
    let before = (deadline_of(waiting.sequence()), client.state.lock().cancelled.len());

    // Act
    process.refuse(slow.sequence(), "threads", &too_long_text()).expect("the client reads");
    process.respond(marker.sequence(), "threads", &json!({"threads": []})).expect("the client reads");
    let marker_answer = fake_adapter.wait_for(marker);

    // Assert
    let after = (deadline_of(waiting.sequence()), client.state.lock().cancelled.len());
    assert_eq!((has_cancelled, received), (true, 4));
    assert_eq!(marker_answer, Some(Ok(AdapterResponse::Threads(Vec::new()))));
    assert!(before.0.is_some() && after.0 > before.0, "the late answer did not count: {before:?}, {after:?}");
    assert_eq!((before.1, after.1), (1, 0));
}

/// Covers DEBUGRUN-026: an event that is too long is told as left out, with its length and what its name alone tells, in its place among the others.
#[test]
fn events_when_an_event_is_too_long_should_report_that_it_was_left_out() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let events = client.events();
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    let text = too_long_text();
    let cases = [
        ("stopped", LeftOutEvent::Paused),
        ("continued", LeftOutEvent::Resumed),
        ("exited", LeftOutEvent::Exited),
        ("terminated", LeftOutEvent::Terminated),
        ("output", LeftOutEvent::Other),
        ("no event of the protocol", LeftOutEvent::Other),
    ];

    for (name, expected) in cases {
        // Act
        process.send_event(name, &json!({"text": text})).expect("the client reads");
        process.send_event("initialized", &json!({})).expect("the client reads");

        // Assert
        let first = fake_adapter.next_event(&events);
        let is_expected = matches!(first, Some(DebugAdapterEvent::MessageLeftOut { length, event }) if length > MAXIMUM_MESSAGE_LENGTH && event == expected);
        assert!(is_expected, "event: {name}, unexpected: {first:?}");
        assert_eq!(fake_adapter.next_event(&events), Some(DebugAdapterEvent::Initialized), "event: {name}");
    }
}

/// Covers DEBUGRUN-026: a message that is nested too deeply is taken as one that is too long is: an answer fails its request alone, with the reason, an event
/// is told as left out with what its name tells, and what follows is read.
#[test]
fn request_when_messages_are_nested_too_deeply_should_fail_alone_and_leave_out_events() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let events = client.events();
    let deep = (0..200).fold(json!([]), |inner, _| json!([inner]));
    let deep_request = client.request(AdapterRequest::Threads);
    let next_request = client.request(AdapterRequest::Threads);
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");

    // Act
    process.send_event("stopped", &deep).expect("the client reads");
    process.respond(deep_request.sequence(), "threads", &deep).expect("the client reads");
    process.respond(next_request.sequence(), "threads", &json!({"threads": []})).expect("the client reads");
    let answers = [fake_adapter.wait_for(deep_request), fake_adapter.wait_for(next_request)];
    let event = fake_adapter.next_event(&events);

    // Assert
    assert_eq!(answers, [Some(Err(DebugAdapterError::MessageNestedTooDeeply { maximum: 128 })), Some(Ok(AdapterResponse::Threads(Vec::new())))]);
    assert_eq!(event, Some(DebugAdapterEvent::DeepMessageLeftOut { event: LeftOutEvent::Paused }));
}

/// Covers DEBUGRUN-026: an event that is too long and has no name is left out as one that nobody knows.
#[test]
fn events_when_an_event_that_is_too_long_has_no_name_should_report_an_unknown_one() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let events = client.events();
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");

    // Act
    process.send_message(&json!({"type": "event", "body": {"text": too_long_text()}})).expect("the client reads");

    // Assert
    let event = fake_adapter.next_event(&events);
    assert!(matches!(event, Some(DebugAdapterEvent::MessageLeftOut { event: LeftOutEvent::Other, .. })), "unexpected event: {event:?}");
}

/// Covers DEBUGRUN-026: a debugger that does not take what is written to it is given up as well, also when nobody wants the answer to that message any more.
/// The request behind it was never written, so the reason names the one that was not taken.
#[test]
fn set_answer_time_limit_when_the_debugger_takes_no_message_should_stop_it_and_say_which_one() {
    // Arrange
    let fake_adapter = FakeDebugAdapter::default();
    let (release, held) = mpsc::channel::<()>();
    let (is_writing, writes) = mpsc::channel::<()>();
    let connector = fake_adapter.connector();
    let connect = move || Ok(AdapterConnection { writer: Box::new(HeldWriter { is_writing, held }), ..connector()? });
    let client = DebugAdapterClient::with_connection(connect, ANSWER_TIME_LIMIT);
    let process = fake_adapter.next_start();
    let unwanted = client.request(AdapterRequest::ConfigurationDone);
    let began_to_write = writes.recv();
    drop(unwanted);
    let pending = client.request(AdapterRequest::Threads);

    // Act
    client.set_answer_time_limit(SHORT_TIME_LIMIT);

    // Assert
    let answer = fake_adapter.wait_for(pending);
    assert!(process.is_some() && began_to_write.is_ok(), "the client writes to the debugger");
    assert!(
        matches!(&answer, Some(Err(DebugAdapterError::AdapterStopped { reason })) if reason.contains("configurationDone")),
        "unexpected answer: {answer:?}"
    );
    drop(release);
}

/// Covers DEBUGRUN-026: the limits are those of the specification.
#[test]
fn start_when_rustide_makes_the_client_should_let_the_start_take_longer_than_an_answer() {
    // Act
    let limits = (START_TIME_LIMIT, ANSWER_TIME_LIMIT);

    // Assert
    assert_eq!(limits, (Duration::from_mins(1), Duration::from_secs(20)));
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

/// The words with which the debugger tells a second time, as text on the error stream, why it could not evaluate a condition.
const TOLD_TWICE: &str = "Breakpoint error: error CS0103: The name 'missing' does not exist - shop/Cart.cs:22\n";

/// Returns what the debugger says of a breakpoint when it could not evaluate its condition for the reason `message`.
fn failed_condition(message: &str) -> Value {
    json!({"reason": "changed", "breakpoint": {"id": 1, "line": 22, "verified": true, "message": message}})
}

/// Returns the events that a client reports for `sent`, the events of the debugger with their bodies, and for one more that ends the list.
fn events_for(sent: &[(&str, Value)]) -> Vec<DebugAdapterEvent> {
    let fake_adapter = FakeDebugAdapter::default();
    let client = fake_adapter.client();
    let events = client.events();
    let mut process = fake_adapter.next_start().expect("the client starts the debugger");
    for (name, body) in sent {
        process.send_event(name, body).expect("the client reads");
    }
    process.send_event("thread", &json!({"reason": "started", "threadId": 99})).expect("the client reads");
    let last = DebugAdapterEvent::ThreadStarted { thread_id: DebuggedThreadId::new(99) };
    iter::from_fn(|| fake_adapter.next_event(&events)).take_while(|event| *event != last).collect()
}

/// Covers BREAKPOINT-083: why a condition could not be evaluated is reported once, although the debugger writes it as text, too.
#[test]
fn events_when_the_debugger_writes_the_error_of_a_condition_should_tell_it_once() {
    // Act
    let reported = events_for(&[
        ("output", json!({"category": "stderr", "output": TOLD_TWICE})),
        ("breakpoint", failed_condition("error CS0103: The name 'missing' does not exist")),
    ]);

    // Assert
    assert!(matches!(reported.as_slice(), [DebugAdapterEvent::BreakpointChanged { .. }]), "reported: {reported:?}");
}

/// Covers BREAKPOINT-083: text that only looks like such an error is the program's own and stays, in its place among the other events: when something else
/// follows it, when it is not on the error stream, and when it does not begin so.
#[test]
fn events_when_a_program_writes_what_looks_like_such_an_error_should_keep_it() {
    let reason = "error CS0103: The name 'missing' does not exist";
    let paused = ("stopped", json!({"reason": "step", "threadId": 1, "allThreadsStopped": true}));
    let cases = [
        ("a pause follows", "stderr", TOLD_TWICE.to_owned(), paused),
        ("another error follows", "stderr", TOLD_TWICE.to_owned(), ("breakpoint", failed_condition("error CS1002: ; expected"))),
        ("an empty message follows", "stderr", TOLD_TWICE.to_owned(), ("breakpoint", failed_condition(""))),
        ("the same text follows", "stderr", TOLD_TWICE.to_owned(), ("output", json!({"category": "stderr", "output": "more"}))),
        ("it is no error stream", "stdout", TOLD_TWICE.to_owned(), ("breakpoint", failed_condition(reason))),
        ("it begins otherwise", "stderr", format!("Shop: {TOLD_TWICE}"), ("breakpoint", failed_condition(reason))),
    ];
    for (case, category, text, next) in cases {
        // Act
        let reported = events_for(&[("output", json!({"category": category, "output": text})), next]);

        // Assert
        let [DebugAdapterEvent::Output { text: kept, .. }, _] = reported.as_slice() else { panic!("{case}: {reported:?}") };
        assert_eq!(*kept, text, "{case}");
    }
}

/// Covers BREAKPOINT-083: such text of a program is reported also when nothing follows it, and when the debugger is gone after it, before that is reported.
#[test]
fn events_when_nothing_follows_what_looks_like_such_an_error_should_report_it() {
    for is_gone in [false, true] {
        // Arrange
        let fake_adapter = FakeDebugAdapter::default();
        let client = fake_adapter.client();
        let events = client.events();
        let mut process = fake_adapter.next_start().expect("the client starts the debugger");

        // Act
        process.send_event("output", &json!({"category": "stderr", "output": TOLD_TWICE})).expect("the client reads");
        let kept_process = if is_gone {
            process.exit();
            None
        } else {
            Some(process)
        };
        let reported = fake_adapter.next_event(&events);

        // Assert
        let expected = DebugAdapterEvent::Output { category: OutputCategory::StandardError, text: TOLD_TWICE.to_owned() };
        assert_eq!(reported, Some(expected), "is gone: {is_gone}");
        assert_eq!(kept_process.is_none(), is_gone);
    }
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
