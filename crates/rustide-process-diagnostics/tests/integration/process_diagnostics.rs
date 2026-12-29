//! Integration tests for [`ProcessDiagnostics`], with a process that the tests control.

use std::time::Duration;

use rustide_platform::ProcessUsage;
use rustide_process_diagnostics::{
    CollectedGeneration, DiagnosticSource, GarbageCollection, ProcessDiagnosticsError, ProcessDiagnosticsEvent, SessionClock, ThrownException,
    UsageMeasurement,
    fixtures::{DrivenEvents, FakeMeasuredProcess, FakeRuntimeAnswer, FakeTrace, FakeTraceEvent},
};

/// Returns whether `event` is a value of memory and processor.
const fn is_usage(event: &ProcessDiagnosticsEvent) -> bool {
    matches!(event, ProcessDiagnosticsEvent::UsageMeasured(_))
}

/// Returns whether `event` says that a source has failed.
const fn is_failure(event: &ProcessDiagnosticsEvent) -> bool {
    matches!(event, ProcessDiagnosticsEvent::SourceFailed { .. })
}

/// Returns the values of memory and processor among `events`.
fn usages(events: &[ProcessDiagnosticsEvent]) -> Vec<UsageMeasurement> {
    let usage = |event: &ProcessDiagnosticsEvent| if let ProcessDiagnosticsEvent::UsageMeasured(usage) = event { Some(*usage) } else { None };
    events.iter().filter_map(usage).collect()
}

/// Returns the garbage collections among `events`.
fn collections(events: &[ProcessDiagnosticsEvent]) -> Vec<GarbageCollection> {
    let collection = |event: &ProcessDiagnosticsEvent| if let ProcessDiagnosticsEvent::GarbageCollected(collection) = event { Some(*collection) } else { None };
    events.iter().filter_map(collection).collect()
}

/// Returns why garbage collections could not be collected, by what `events` say.
fn runtime_failure(events: &[ProcessDiagnosticsEvent]) -> Option<&ProcessDiagnosticsError> {
    events.iter().find_map(|event| match event {
        ProcessDiagnosticsEvent::SourceFailed { source: DiagnosticSource::GarbageCollections, error } => Some(error),
        ProcessDiagnosticsEvent::SourceFailed { .. }
        | ProcessDiagnosticsEvent::UsageMeasured(_)
        | ProcessDiagnosticsEvent::GarbageCollected(_)
        | ProcessDiagnosticsEvent::ExceptionThrown(_)
        | ProcessDiagnosticsEvent::HeapTold { .. } => None,
    })
}

/// Returns the answer of a runtime that tells of one collection.
fn one_collection() -> Vec<u8> {
    FakeTrace::new(0, 1_000).with_collection_kind().with_events(&[FakeTraceEvent::collection(1, 1, 2)]).into_answer()
}

/// Covers DIAGTOOLS-041 and DIAGTOOLS-046.
#[test]
fn start_when_the_process_runs_should_report_its_memory_at_rising_times() {
    // Arrange
    let process = FakeMeasuredProcess::default();
    let clock = SessionClock::start();

    // Act
    let (_collection, events) = process.start(&clock);

    // Assert
    let mut driven = DrivenEvents::new(events);
    let mut read = driven.until(is_usage);
    process.set_usage(ProcessUsage { private_bytes: 2_000, processor_time: Duration::from_secs(1) });
    read.extend(driven.until(|event| matches!(event, ProcessDiagnosticsEvent::UsageMeasured(usage) if usage.private_bytes == 2_000)));
    let values = usages(&read);
    assert_eq!(values.first().map(|usage| usage.private_bytes), Some(1_000));
    assert_eq!(values.last().map(|usage| usage.private_bytes), Some(2_000));
    assert!(values.is_sorted_by(|earlier, later| earlier.time < later.time), "{values:?}");
    assert!(values.iter().any(|usage| usage.processor_share.percent() > 0.0), "{values:?}");
}

/// Covers DIAGTOOLS-043.
#[test]
fn start_when_the_runtime_tells_of_a_collection_should_report_it_with_a_time_of_the_session() {
    // Arrange
    let process = FakeMeasuredProcess::with_answers([FakeRuntimeAnswer::Sends(one_collection())]);
    let clock = SessionClock::start();

    // Act
    let (_collection, events) = process.start(&clock);

    // Assert
    let read = DrivenEvents::new(events).until(|event| matches!(event, ProcessDiagnosticsEvent::GarbageCollected(_)));
    let found = collections(&read);
    assert_eq!(found.iter().map(|collection| (collection.number, collection.generation)).collect::<Vec<_>>(), [(1, CollectedGeneration::Two)]);
    assert!(found[0].time <= clock.session_time());
}

/// Covers DIAGTOOLS-144.
#[test]
fn start_when_the_runtime_tells_of_an_exception_should_report_it_with_a_time_of_the_session() {
    // Arrange
    let trace = FakeTrace::new(0, 1_000).with_exception_kind().with_events(&[FakeTraceEvent::exception(1, "System.FormatException", "no number")]);
    let process = FakeMeasuredProcess::with_answers([FakeRuntimeAnswer::Sends(trace.into_answer())]);
    let clock = SessionClock::start();

    // Act
    let (_collection, events) = process.start_for_exceptions(&clock);

    // Assert
    let read = DrivenEvents::new(events).until(|event| matches!(event, ProcessDiagnosticsEvent::ExceptionThrown(_)));
    let thrown = read.iter().find_map(|event| if let ProcessDiagnosticsEvent::ExceptionThrown(thrown) = event { Some(thrown) } else { None });
    let now = clock.session_time();
    let is_expected = |exception: &&ThrownException| exception.type_name == "System.FormatException" && exception.message == "no number";
    assert!(thrown.filter(is_expected).is_some_and(|exception| exception.thread_id == FakeTrace::THREAD_ID && exception.time <= now), "{thrown:?}");
}

/// Covers DIAGTOOLS-114 and DIAGTOOLS-144: a runtime that does not tell of exceptions has failed for these, and memory and processor go on.
#[test]
fn start_when_the_runtime_refuses_to_tell_of_exceptions_should_report_it_for_them_and_go_on() {
    // Arrange
    let refusal = b"DOTNET_IPC_V1\0\x18\0\xFF\xFF\0\0\x85\x13\x13\x80".to_vec();
    let process = FakeMeasuredProcess::with_answers([FakeRuntimeAnswer::SendsAndCloses(refusal)]);

    // Act
    let (_collection, events) = process.start_for_exceptions(&SessionClock::start());

    // Assert
    let mut driven = DrivenEvents::new(events);
    let read = driven.until(is_failure);
    let expected =
        ProcessDiagnosticsEvent::SourceFailed { source: DiagnosticSource::Exceptions, error: ProcessDiagnosticsError::RuntimeRefused { code: 0x8013_1385 } };
    assert!(read.contains(&expected), "{read:?}");
    assert!(driven.until(is_usage).iter().any(is_usage));
}

/// Covers DIAGTOOLS-048 and DIAGTOOLS-113: no value lies past the pause, and the values go on after it.
#[test]
fn pause_when_the_collection_runs_should_add_nothing_until_the_program_goes_on() {
    // Arrange
    let process = FakeMeasuredProcess::with_answers([FakeRuntimeAnswer::NotListening, FakeRuntimeAnswer::Sends(one_collection())]);
    let clock = SessionClock::start();
    let (_collection, events) = process.start(&clock);
    let mut driven = DrivenEvents::new(events);
    let mut read = driven.until(is_usage);

    // Act
    let at_the_pause = clock.pause();
    process.set_usage(ProcessUsage { private_bytes: 3_000, processor_time: Duration::from_secs(5) });
    if collections(&read).is_empty() {
        read.extend(driven.until(|event| matches!(event, ProcessDiagnosticsEvent::GarbageCollected(_))));
    }
    let count_in_the_pause = usages(&read).iter().filter(|usage| usage.time > at_the_pause).count();
    clock.resume();
    let later = driven.until(|event| matches!(event, ProcessDiagnosticsEvent::UsageMeasured(usage) if usage.time > at_the_pause));

    // Assert
    assert_eq!(count_in_the_pause, 0);
    assert!(collections(&read).iter().all(|collection| collection.time <= at_the_pause));
    assert!(usages(&later).last().is_some_and(|usage| usage.time > at_the_pause), "{later:?}");
}

/// Covers DIAGTOOLS-114: the end of the program is no failure of a source.
#[test]
fn next_when_the_process_ends_should_end_without_a_failure() {
    // Arrange
    let answers = [
        ("a runtime that never listened", FakeRuntimeAnswer::NotListening),
        ("a runtime that never answered", FakeRuntimeAnswer::Silent),
        ("a runtime that told of events", FakeRuntimeAnswer::Sends(one_collection())),
        ("a runtime that closed the connection", FakeRuntimeAnswer::SendsAndCloses(FakeTrace::new(0, 1_000).ended().into_answer())),
    ];

    for (case, answer) in answers {
        let process = FakeMeasuredProcess::with_answers([answer]);
        process.end();
        let (_collection, events) = process.start(&SessionClock::start());

        // Act
        let read = DrivenEvents::new(events).read_rest();

        // Assert
        assert!(!read.iter().any(is_failure), "case: {case}, {read:?}");
    }
}

/// Covers DIAGTOOLS-114: a runtime stops telling a while before its program has ended.
#[test]
fn next_when_the_process_ends_after_its_runtime_stopped_should_end_without_a_failure() {
    // Arrange
    let answer =
        FakeRuntimeAnswer::SendsAndCloses(FakeTrace::new(0, 1_000).with_collection_kind().with_events(&[FakeTraceEvent::collection(1, 1, 0)]).into_answer());
    let process = FakeMeasuredProcess::with_answers([answer]);
    let clock = SessionClock::start();
    // The time that the process has for its end does not pass in a pause.
    clock.pause();
    let (_collection, events) = process.start(&clock);
    let mut driven = DrivenEvents::new(events);
    let mut read = driven.until(|event| matches!(event, ProcessDiagnosticsEvent::GarbageCollected(_)));

    // Act
    process.end();
    read.extend(driven.read_rest());

    // Assert
    assert_eq!(collections(&read).len(), 1);
    assert!(!read.iter().any(is_failure), "{read:?}");
}

/// Covers DIAGTOOLS-110: nothing goes on behind a handle that was dropped, also when the runtime never answers and the program is paused.
#[test]
fn drop_when_the_collection_runs_should_end_the_events() {
    // Arrange
    let answers = [FakeRuntimeAnswer::NotListening, FakeRuntimeAnswer::Silent, FakeRuntimeAnswer::Sends(one_collection())];

    for answer in answers {
        let clock = SessionClock::start();
        let (collection, events) = FakeMeasuredProcess::with_answers([answer.clone()]).start(&clock);
        clock.pause();

        // Act
        drop(collection);

        // Assert
        let read = DrivenEvents::new(events).read_rest();
        assert!(!read.iter().any(is_failure), "answer: {answer:?}, {read:?}");
    }
}

#[test]
fn drop_when_the_runtime_tells_of_events_should_ask_it_to_stop() {
    // Arrange
    let process = FakeMeasuredProcess::with_answers([FakeRuntimeAnswer::Sends(one_collection())]);
    let (collection, events) = process.start(&SessionClock::start());
    let mut driven = DrivenEvents::new(events);
    driven.until(|event| matches!(event, ProcessDiagnosticsEvent::GarbageCollected(_)));

    // Act
    drop(collection);
    driven.read_rest();

    // Assert
    let requests = process.requests();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[1][16..], [2, 1, 0, 0, 99, 0, 0, 0, 0, 0, 0, 0], "stops the session that the answer named");
}

/// Covers DIAGTOOLS-114.
#[test]
fn start_when_the_runtime_is_not_ready_at_first_should_ask_again() {
    // Arrange
    let not_ready = b"DOTNET_IPC_V1\0\x18\0\xFF\xFF\0\0\x5B\x13\x13\x80".to_vec();
    let process = FakeMeasuredProcess::with_answers([
        FakeRuntimeAnswer::NotListening,
        FakeRuntimeAnswer::SendsAndCloses(Vec::new()),
        FakeRuntimeAnswer::SendsAndCloses(not_ready),
        FakeRuntimeAnswer::Sends(one_collection()),
    ]);

    // Act
    let (_collection, events) = process.start(&SessionClock::start());

    // Assert
    let read = DrivenEvents::new(events).until(|event| matches!(event, ProcessDiagnosticsEvent::GarbageCollected(_)));
    assert_eq!(collections(&read).len(), 1);
    assert_eq!(runtime_failure(&read), None);
}

/// Covers DIAGTOOLS-008 and DIAGTOOLS-114.
#[test]
fn start_when_the_runtime_does_not_begin_in_time_should_report_why_and_go_on_with_memory() {
    // Arrange
    let limit = Duration::from_millis(10);
    let cases = [
        (FakeRuntimeAnswer::NotListening, ProcessDiagnosticsError::NoRuntime { limit }),
        (FakeRuntimeAnswer::Silent, ProcessDiagnosticsError::NoAnswer { limit }),
    ];

    for (answer, expected) in cases {
        let process = FakeMeasuredProcess::with_answers([answer]);

        // Act
        let (_collection, events) = process.start_with_answer_limit(&SessionClock::start(), limit);

        // Assert
        let mut driven = DrivenEvents::new(events);
        let read = driven.until(is_failure);
        assert_eq!(runtime_failure(&read), Some(&expected));
        assert!(driven.until(is_usage).iter().any(is_usage));
    }
}

/// Covers DIAGTOOLS-114: a paused program cannot answer, which is no failure.
#[test]
fn start_when_the_program_is_paused_should_not_count_the_pause_against_the_runtime() {
    // Arrange
    let clock = SessionClock::start();
    clock.pause();
    let silent = vec![FakeRuntimeAnswer::NotListening; 50];
    let process = FakeMeasuredProcess::with_answers(silent.into_iter().chain([FakeRuntimeAnswer::Sends(one_collection())]));

    // Act
    let (_collection, events) = process.start_with_answer_limit(&clock, Duration::from_millis(1));

    // Assert
    let read = DrivenEvents::new(events).until(|event| matches!(event, ProcessDiagnosticsEvent::GarbageCollected(_)));
    assert_eq!(runtime_failure(&read), None);
    assert_eq!(collections(&read).len(), 1);
}

/// Covers DIAGTOOLS-008.
#[test]
fn start_when_the_system_refuses_the_numbers_should_report_why_and_go_on_with_collections() {
    // Arrange
    let not_yet = vec![FakeRuntimeAnswer::NotListening; 5];
    let process = FakeMeasuredProcess::with_answers(not_yet.into_iter().chain([FakeRuntimeAnswer::Sends(one_collection())]));
    process.refuse_usage();

    // Act
    let (_collection, events) = process.start(&SessionClock::start());

    // Assert
    let mut driven = DrivenEvents::new(events);
    let mut read = driven.until(is_failure);
    if collections(&read).is_empty() {
        read.extend(driven.until(|event| matches!(event, ProcessDiagnosticsEvent::GarbageCollected(_))));
    }
    let is_refusal = |event: &ProcessDiagnosticsEvent| {
        matches!(event, ProcessDiagnosticsEvent::SourceFailed { source: DiagnosticSource::ProcessUsage, error: ProcessDiagnosticsError::UsageRefused { .. } })
    };
    assert_eq!(read.iter().filter(|event| is_refusal(event)).count(), 1, "{read:?}");
    assert_eq!(collections(&read).len(), 1);
}

#[test]
fn start_when_the_runtime_refuses_should_report_its_code() {
    // Arrange
    let refusal = b"DOTNET_IPC_V1\0\x18\0\xFF\xFF\0\0\x85\x13\x13\x80".to_vec();
    let process = FakeMeasuredProcess::with_answers([FakeRuntimeAnswer::SendsAndCloses(refusal)]);

    // Act
    let (_collection, events) = process.start(&SessionClock::start());

    // Assert
    let read = DrivenEvents::new(events).until(is_failure);
    assert_eq!(runtime_failure(&read), Some(&ProcessDiagnosticsError::RuntimeRefused { code: 0x8013_1385 }));
}

#[test]
fn start_when_the_runtime_stops_telling_while_the_program_runs_should_report_it() {
    // Arrange
    let endings = [FakeTrace::new(0, 1_000), FakeTrace::new(0, 1_000).ended()];

    for ending in endings {
        let process = FakeMeasuredProcess::with_answers([FakeRuntimeAnswer::SendsAndCloses(ending.into_answer())]);

        // Act
        let (_collection, events) = process.start(&SessionClock::start());

        // Assert
        let read = DrivenEvents::new(events).until(is_failure);
        assert_eq!(runtime_failure(&read), Some(&ProcessDiagnosticsError::RuntimeStopped));
    }
}
