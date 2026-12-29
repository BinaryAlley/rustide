//! Integration tests for listening to what survives the collections of a program.

use std::{sync::mpsc::Receiver, time::Duration};

use proptest::{collection, prelude::*};
use rustide_process_diagnostics::{
    HeapPart, SessionClock, SurvivalError, SurvivalEvent,
    fixtures::{FakeHeapRequest, FakeHeapRuntime, FakeHeapStep},
};

/// How long is waited for what always comes in the end. It only keeps a broken test from hanging.
const PATIENCE: Duration = Duration::from_secs(60);

/// Returns two collections in which something survives.
fn two_collections() -> Vec<FakeHeapStep> {
    let collection = |number: u32| {
        [
            FakeHeapStep::At(i64::from(number) * 100),
            FakeHeapStep::blocking_collection(number, 0),
            FakeHeapStep::stretch(HeapPart::Generation0, 0x1000, 0x1000),
            FakeHeapStep::moved(0, &[(0x1100, 0x1000, 64)]),
            FakeHeapStep::summary(true),
            FakeHeapStep::end_of_collection(number, 0),
        ]
    };
    [collection(1), collection(2)].concat()
}

/// Returns the next event of a watch.
#[expect(clippy::expect_used, reason = "A test cannot go on without it.")]
fn next(events: &Receiver<SurvivalEvent>) -> SurvivalEvent {
    events.recv_timeout(PATIENCE).expect("the watch goes on or ends")
}

/// Covers MEMPROF-044: once the runtime listens it tells each collection, also when nothing follows the last one for a while.
#[test]
fn start_when_the_program_collects_should_tell_each_collection() {
    // Arrange
    let runtime = FakeHeapRuntime::telling(&[]).with_survivors(&two_collections());

    // Act
    let (watch, events) = runtime.watch_survivors(&SessionClock::start());
    let told = [next(&events), next(&events), next(&events)];

    // Assert
    assert_eq!(told[0], SurvivalEvent::Listening);
    let numbers = told[1..].iter().map(|event| match event {
        SurvivalEvent::Collected(collection) => collection.number,
        SurvivalEvent::Listening | SurvivalEvent::Ended(_) => panic!("it is no collection: {event:?}"),
    });
    assert_eq!(numbers.collect::<Vec<_>>(), [1, 2]);
    drop(watch);
}

/// Covers MEMPROF-044: nobody has to wait for the end, and the runtime is told to stop.
#[test]
fn drop_when_the_runtime_listens_should_ask_it_to_stop_and_tell_nothing_more() {
    // Arrange
    let runtime = FakeHeapRuntime::telling(&[]).with_survivors(&[]);
    let (watch, events) = runtime.watch_survivors(&SessionClock::start());
    assert_eq!(next(&events), SurvivalEvent::Listening);

    // Act
    drop(watch);
    let requests = runtime.requests_when(|requests| requests.iter().any(|request| matches!(request, FakeHeapRequest::Stop(_))));

    // Assert
    assert!(matches!(requests.as_slice(), [first, FakeHeapRequest::Stop(_)] if first.is_for_survivors()), "{requests:?}");
    assert!(events.recv_timeout(PATIENCE).is_err(), "nothing follows, and the thread ends");
}

/// Covers MEMPROF-044: a watch that cannot go on says why, once.
#[test]
fn start_when_the_runtime_cannot_tell_should_end_with_the_reason() {
    let without_first = two_collections().into_iter().skip(6);
    let gap = [vec![FakeHeapStep::Lost(1)], without_first.collect()].concat();
    let ended = FakeHeapRuntime::telling(&[]);
    ended.end();
    let cases = [
        ("an event was lost", FakeHeapRuntime::telling(&[]).with_survivors(&gap), true, SurvivalError::EventsLost),
        ("the program has ended", ended, false, SurvivalError::Stopped),
    ];

    for (case, runtime, listens, expected) in cases {
        // Act
        let (_watch, events) = runtime.watch_survivors(&SessionClock::start());

        // Assert
        if listens {
            assert_eq!(next(&events), SurvivalEvent::Listening, "case: {case}");
        }
        assert_eq!(next(&events), SurvivalEvent::Ended(expected), "case: {case}");
        assert!(events.recv_timeout(PATIENCE).is_err(), "case: {case}: nothing follows the end");
    }
}

/// Covers MEMPROF-039: a runtime that does not answer in time is given up with a reason.
#[test]
fn start_when_nobody_listens_should_say_that_there_is_no_runtime() {
    // Arrange
    let runtime = FakeHeapRuntime::not_listening().with_begin_limit(Duration::ZERO);

    // Act
    let (_watch, events) = runtime.watch_survivors(&SessionClock::start());

    // Assert
    assert!(matches!(next(&events), SurvivalEvent::Ended(SurvivalError::Runtime { .. })));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Covers MEMPROF-124: whatever stretches a runtime tells, in whatever order, each collection is told as it was or the watch ends without a panic.
    #[test]
    fn start_when_the_runtime_tells_nonsense_should_always_end_or_go_on(
        numbers in collection::vec((0_u32..6, 0_u32..4, any::<u64>(), any::<u64>(), any::<u64>()), 0..12),
    ) {
        // Arrange
        let steps = numbers.iter().map(|(kind, number, first, second, third)| match kind {
            0 => FakeHeapStep::blocking_collection(*number, 2),
            1 => FakeHeapStep::background_collection(*number),
            2 => FakeHeapStep::end_of_collection(*number, 2),
            3 => FakeHeapStep::staying(*number, &[(*first, *second)]),
            4 => FakeHeapStep::moved(*number, &[(*first, *second, *third)]),
            _ => FakeHeapStep::stretch(HeapPart::Generation2, *first, *second),
        });
        let runtime = FakeHeapRuntime::telling(&[]).with_survivors(&steps.collect::<Vec<_>>());

        // Act
        let (_watch, events) = runtime.watch_survivors(&SessionClock::start());
        let first = next(&events);
        runtime.end();
        let rest = events.iter().last();

        // Assert
        prop_assert_eq!(first, SurvivalEvent::Listening);
        prop_assert!(matches!(rest, Some(SurvivalEvent::Ended(_))), "{:?}", rest);
    }
}
