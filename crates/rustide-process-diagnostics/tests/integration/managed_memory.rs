//! Integration tests for what a runtime tells of its heap, with a process that the tests control.

use std::time::Duration;

use rustide_process_diagnostics::{
    HeapFact, HeapSizes, ProcessDiagnosticsError, ProcessDiagnosticsEvent, SessionClock,
    fixtures::{DrivenEvents, FakeMeasuredProcess, FakeRuntimeAnswer, FakeTrace, FakeTraceEvent},
};

/// Returns whether `bytes` have `text` in them as a runtime writes texts.
fn has_text(bytes: &[u8], text: &str) -> bool {
    let units: Vec<u8> = text.encode_utf16().flat_map(u16::to_le_bytes).collect();
    bytes.windows(units.len()).any(|window| window == units)
}

/// Returns the answer of a runtime that tells `events` of its heap.
fn answer(events: &[FakeTraceEvent]) -> FakeRuntimeAnswer {
    FakeRuntimeAnswer::Sends(FakeTrace::new(0, 1_000).with_heap_kinds().with_events(events).into_answer())
}

/// Covers MEMPROF-023: the sizes come with a time of the session, and the runtime is asked for its counters too.
#[test]
fn start_for_memory_when_the_runtime_tells_the_sizes_should_report_them() {
    // Arrange
    let process = FakeMeasuredProcess::with_answers([answer(&[FakeTraceEvent::collection(1, 1, 2), FakeTraceEvent::heap_sizes(2, [1, 2, 3, 4, 5])])]);
    let clock = SessionClock::start();

    // Act
    let (_collection, events) = process.start_for_memory(&clock);

    // Assert
    let read = DrivenEvents::new(events).until(|event| matches!(event, ProcessDiagnosticsEvent::HeapTold { .. }));
    let sizes = HeapSizes { generations: [1, 2, 3], large: 4, pinned: 5 };
    let has_sizes = |event: &ProcessDiagnosticsEvent| matches!(event, ProcessDiagnosticsEvent::HeapTold { time, fact: HeapFact::Measured(found) } if *found == sizes && *time <= clock.session_time());
    assert!(read.iter().any(has_sizes), "{read:?}");
    assert!(read.iter().any(|event| matches!(event, ProcessDiagnosticsEvent::GarbageCollected(_))), "{read:?}");
    let request = process.requests().concat();
    assert!(has_text(&request, "System.Runtime") && has_text(&request, "EventCounterIntervalSec=1"));
}

/// Covers DIAGTOOLS-043, MEMPROF-132: a debugging session, which does not ask for the memory, is told no sizes.
#[test]
fn start_when_the_runtime_tells_the_sizes_should_leave_them_out() {
    // Arrange
    let process = FakeMeasuredProcess::with_answers([answer(&[FakeTraceEvent::heap_sizes(1, [1, 2, 3, 4, 5]), FakeTraceEvent::collection(2, 1, 2)])]);

    // Act
    let (_collection, events) = process.start(&SessionClock::start());

    // Assert
    let read = DrivenEvents::new(events).until(|event| matches!(event, ProcessDiagnosticsEvent::GarbageCollected(_)));
    assert!(!read.iter().any(|event| matches!(event, ProcessDiagnosticsEvent::HeapTold { .. })), "{read:?}");
}

/// Covers MEMPROF-024: it is over when the collection has ended, and the runtime is asked to stop telling.
#[test]
fn collect_garbage_when_the_collection_ends_should_succeed() {
    // Arrange
    let process = FakeMeasuredProcess::with_answers([answer(&[FakeTraceEvent::collection(1, 1, 2), FakeTraceEvent::collection_end(4, 1)])]);

    // Act
    let outcome = process.collect_garbage(Duration::from_secs(3_600));

    // Assert
    assert_eq!(outcome, Ok(()));
    assert_eq!(process.requests().len(), 2);
}

/// Covers MEMPROF-024: what never ends, a program that has gone and a runtime that is not there are told as such.
#[test]
fn collect_garbage_when_no_collection_ends_should_say_why() {
    let limit = Duration::from_millis(50);
    let cases = [
        (answer(&[FakeTraceEvent::collection(1, 1, 2)]), ProcessDiagnosticsError::NoAnswer { limit }),
        (FakeRuntimeAnswer::NotListening, ProcessDiagnosticsError::NoRuntime { limit }),
        (FakeRuntimeAnswer::SendsAndCloses(FakeTrace::new(0, 1_000).into_answer()), ProcessDiagnosticsError::RuntimeStopped),
    ];
    for (told, expected) in cases {
        // Act
        let outcome = FakeMeasuredProcess::with_answers([told]).collect_garbage(limit);

        // Assert
        assert_eq!(outcome, Err(expected));
    }
}
