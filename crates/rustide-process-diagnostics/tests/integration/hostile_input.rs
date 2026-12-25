//! Hostile-input tests for [`rustide_process_diagnostics::ProcessDiagnostics`]: what no well-behaved runtime sends. The program that is debugged can be
//! anything.

use std::thread;

use rustide_process_diagnostics::{
    DiagnosticSource, ProcessDiagnosticsError, ProcessDiagnosticsEvent, ProcessDiagnosticsEvents, SessionClock,
    fixtures::{DrivenEvents, FakeMeasuredProcess, FakeRuntimeAnswer, FakeTrace, FakeTraceEvent},
};

/// Covers DIAGTOOLS-114: nonsense ends the garbage collections with a reason, once, and nothing else.
#[test]
fn start_when_the_runtime_sends_nonsense_should_report_it_once_and_go_on_with_memory() {
    // Arrange
    let answer_header = |size: u16| [&b"DOTNET_IPC_V1\0"[..], &size.to_le_bytes(), &[0xFF, 0, 0, 0]].concat();
    let cases = [
        ("random bytes in the place of the answer", vec![0xA5; 4_096]),
        ("an answer that is smaller than its header", answer_header(3)),
        ("an answer without a session", answer_header(20)),
        ("an answer of the largest size", [answer_header(u16::MAX), vec![0; 65_515], vec![0; 100]].concat()),
        ("no trace behind the answer", [answer_header(28), vec![0; 4_096]].concat()),
        ("a block of 2 GB", FakeTrace::new(0, 1).with_object_of_size("EventBlock", i32::MAX, &[]).into_answer()),
        ("a generation that does not exist", {
            FakeTrace::new(0, 1).with_collection_kind().with_events(&[FakeTraceEvent::collection(0, 1, u32::MAX)]).into_answer()
        }),
    ];

    for (case, bytes) in cases {
        let process = FakeMeasuredProcess::with_answers([FakeRuntimeAnswer::Sends(bytes)]);

        // Act
        let (collection, events) = process.start(&SessionClock::start());

        // Assert
        let mut driven = DrivenEvents::new(events);
        let mut read = driven.until(|event| matches!(event, ProcessDiagnosticsEvent::SourceFailed { .. }));
        let later = driven.until(|event| matches!(event, ProcessDiagnosticsEvent::UsageMeasured(_)));
        let goes_on = later.iter().any(|event| matches!(event, ProcessDiagnosticsEvent::UsageMeasured(_)));
        drop(collection);
        read.extend(later);
        read.extend(driven.read_rest());
        let failures: Vec<&ProcessDiagnosticsEvent> = read.iter().filter(|event| matches!(event, ProcessDiagnosticsEvent::SourceFailed { .. })).collect();
        let is_expected = matches!(
            failures.as_slice(),
            [ProcessDiagnosticsEvent::SourceFailed { source: DiagnosticSource::GarbageCollections, error: ProcessDiagnosticsError::Unreadable { .. } }]
        );
        assert!(is_expected, "case: {case}, {failures:?}");
        assert!(goes_on, "case: {case}");
    }
}

/// Covers DIAGTOOLS-110: events that nobody reads take a limited amount of memory.
#[test]
fn next_when_very_many_collections_waited_should_return_a_limited_number() {
    // Arrange
    let numbers = 1..=u32::try_from(ProcessDiagnosticsEvents::MAXIMUM_WAITING * 2).expect("the number fits");
    let events: Vec<FakeTraceEvent> = numbers.map(|number| FakeTraceEvent::collection(i64::from(number), number, 0)).collect();
    let trace = events.chunks(5_000).fold(FakeTrace::new(0, 1_000).with_collection_kind(), FakeTrace::with_events);
    // Nonsense at the end is reported even when the list is full, which shows that everything before it was read.
    let answer = trace.with_object("Surprise", &[]).into_answer();
    let process = FakeMeasuredProcess::with_answers([FakeRuntimeAnswer::Sends(answer)]);
    let clock = SessionClock::start();
    clock.pause();
    let (_collection, waiting) = process.start(&clock);
    while process.requests().len() < 2 {
        thread::yield_now();
    }

    // Act
    let read = DrivenEvents::new(waiting).next_batch().expect("events wait");

    // Assert
    assert!(read.len() <= ProcessDiagnosticsEvents::MAXIMUM_WAITING + 2, "{} events", read.len());
    assert!(matches!(read.last(), Some(ProcessDiagnosticsEvent::SourceFailed { .. })), "{:?}", read.last());
    assert!(matches!(read.first(), Some(ProcessDiagnosticsEvent::GarbageCollected(first)) if first.number == 1), "{:?}", read.first());
}

#[test]
fn start_when_a_collection_lies_far_in_the_future_should_not_place_it_after_the_present() {
    // Arrange
    let trace = FakeTrace::new(0, 1).with_collection_kind().with_events(&[FakeTraceEvent::collection(i64::MAX, 1, 0)]);
    let process = FakeMeasuredProcess::with_answers([FakeRuntimeAnswer::Sends(trace.into_answer())]);
    let clock = SessionClock::start();

    // Act
    let (_collection, events) = process.start(&clock);

    // Assert
    let read = DrivenEvents::new(events).until(|event| matches!(event, ProcessDiagnosticsEvent::GarbageCollected(_)));
    let now = clock.session_time();
    let is_in_the_past = |event: &ProcessDiagnosticsEvent| matches!(event, ProcessDiagnosticsEvent::GarbageCollected(collection) if collection.time <= now);
    assert!(read.iter().any(is_in_the_past), "{read:?}");
}
