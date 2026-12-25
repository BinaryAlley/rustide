//! Hostile-input tests for [`rustide_process_diagnostics::ProcessDiagnostics`] and [`rustide_process_diagnostics::HeapSnapshotCapture`]: what no well-behaved
//! runtime sends. The program that is debugged can be anything.

use std::{
    fs, thread,
    time::{Duration, Instant},
};

use proptest::{collection, prelude::*};
use rustide_platform::ProcessUsage;
use rustide_process_diagnostics::{
    DiagnosticSource, HeapSnapshotError, HeapSnapshotLimit, ObjectAddress, ProcessDiagnosticsError, ProcessDiagnosticsEvent, ProcessDiagnosticsEvents,
    SessionClock, ThrownException, ToldHeap, ToldObject,
    fixtures::{
        DrivenEvents, DrivenHeapSnapshot, FakeHeapRuntime, FakeHeapStep, FakeHeapTrace, FakeMeasuredProcess, FakeRuntimeAnswer, FakeTrace, FakeTraceEvent,
    },
};

use super::heap_snapshot_capture::{place, take};

/// How long a test waits for something that has to happen. It only keeps a broken test from hanging.
const PATIENCE: Duration = Duration::from_secs(180);

/// A word that only the program knows, in what its runtime sends.
const SECRET: &str = "Quokka";

/// How much session time a runtime has to answer in the tests of one that does not, so that they are quick.
const SHORT_LIMIT: Duration = Duration::from_millis(10);

/// Returns whether `event` is a value of memory and processor.
const fn is_usage(event: &ProcessDiagnosticsEvent) -> bool {
    matches!(event, ProcessDiagnosticsEvent::UsageMeasured(_))
}

/// Returns the sources that failed, by what `events` say, each with its reason.
fn failures(events: &[ProcessDiagnosticsEvent]) -> Vec<(DiagnosticSource, &ProcessDiagnosticsError)> {
    events.iter().filter_map(|event| if let ProcessDiagnosticsEvent::SourceFailed { source, error } = event { Some((*source, error)) } else { None }).collect()
}

/// Returns the numbers of the garbage collections among `events`.
fn collection_numbers(events: &[ProcessDiagnosticsEvent]) -> Vec<u32> {
    let number = |event: &ProcessDiagnosticsEvent| if let ProcessDiagnosticsEvent::GarbageCollected(told) = event { Some(told.number) } else { None };
    events.iter().filter_map(number).collect()
}

/// Returns the exceptions among `events`.
fn exceptions(events: &[ProcessDiagnosticsEvent]) -> Vec<&ThrownException> {
    events.iter().filter_map(|event| if let ProcessDiagnosticsEvent::ExceptionThrown(thrown) = event { Some(thrown) } else { None }).collect()
}

/// Waits until `is_met` holds, which depends on other threads, and returns whether it ever does.
fn wait_until(is_met: impl Fn() -> bool) -> bool {
    let begin = Instant::now();
    while begin.elapsed() < PATIENCE {
        if is_met() {
            return true;
        }
        thread::park_timeout(Duration::from_millis(1));
    }
    false
}

/// Returns `value` in UTF-16 without the zero that a runtime writes at its end.
fn text_without_end(value: &str) -> Vec<u8> {
    value.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

/// Returns the stream of a runtime that tells of three collections, in two blocks.
fn three_collections() -> FakeTrace {
    FakeTrace::new(0, 1_000)
        .with_collection_kind()
        .with_events(&[FakeTraceEvent::collection(1, 1, 0), FakeTraceEvent::collection(2, 2, 1)])
        .with_events(&[FakeTraceEvent::collection(3, 3, 2)])
}

/// Reads the whole file of `heap`.
///
/// # Errors
///
/// Returns the error of the reader.
fn read_to_end(heap: &ToldHeap) -> Result<(), HeapSnapshotError> {
    let mut blocks = heap.open()?;
    while blocks.next_block()?.is_some() {}
    Ok(())
}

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

/// Covers DIAGTOOLS-008 and DIAGTOOLS-114: a runtime that closes the connection after any number of bytes has failed once, what it told before stays, and
/// memory and processor go on.
#[test]
fn start_when_the_runtime_closes_after_any_byte_should_fail_once_and_go_on_with_memory() {
    // Arrange
    let answer = three_collections().into_answer();

    for length in 0..=answer.len() {
        let process = FakeMeasuredProcess::with_answers([FakeRuntimeAnswer::SendsAndCloses(answer[..length].to_vec())]);

        // Act
        let (collection, events) = process.start_with_answer_limit(&SessionClock::start(), SHORT_LIMIT);

        // Assert
        let mut driven = DrivenEvents::new(events);
        let mut read = driven.until(|event| matches!(event, ProcessDiagnosticsEvent::SourceFailed { .. }));
        let later = driven.until(is_usage);
        let goes_on = later.iter().any(is_usage);
        drop(collection);
        read.extend(later);
        read.extend(driven.read_rest());
        let failed: Vec<DiagnosticSource> = failures(&read).into_iter().map(|(source, _)| source).collect();
        assert_eq!((failed, goes_on), (vec![DiagnosticSource::GarbageCollections], true), "after {length} bytes");
        assert!([1, 2, 3].starts_with(&collection_numbers(&read)), "after {length} bytes: {read:?}");
    }
}

/// Covers DIAGTOOLS-008, DIAGTOOLS-110 and DIAGTOOLS-114: a runtime that sends a part of its answer, and then nothing more on a connection that stays open,
/// is not waited for longer than it has time to begin, and memory and processor go on.
#[test]
fn start_when_the_runtime_sends_a_part_of_its_answer_should_stop_waiting_for_the_rest() {
    // Arrange
    let answer = FakeTrace::new(0, 1_000).into_answer();

    // The answer itself has 28 bytes; what follows it is the stream.
    for length in 0..28 {
        let process = FakeMeasuredProcess::with_answers([FakeRuntimeAnswer::Sends(answer[..length].to_vec())]);

        // Act
        let (_collection, events) = process.start_with_answer_limit(&SessionClock::start(), SHORT_LIMIT);

        // Assert
        let mut driven = DrivenEvents::new(events);
        let read = driven.until(|event| matches!(event, ProcessDiagnosticsEvent::SourceFailed { .. }));
        let expected = [(DiagnosticSource::GarbageCollections, &ProcessDiagnosticsError::NoAnswer { limit: SHORT_LIMIT })];
        assert_eq!(failures(&read), expected, "after {length} bytes");
        assert!(driven.until(is_usage).iter().any(is_usage), "after {length} bytes");
    }
}

/// Covers DIAGTOOLS-110 and DIAGTOOLS-114: a stream that stops in the middle of a block or of a number keeps neither memory and processor nor the end of the
/// session waiting, and leaves no thread behind.
#[test]
fn drop_when_the_stream_stands_still_anywhere_should_end_with_no_thread_left() {
    // Arrange
    let answer = three_collections().into_answer();

    for length in (28..answer.len()).step_by(5) {
        let process = FakeMeasuredProcess::with_answers([FakeRuntimeAnswer::Sends(answer[..length].to_vec())]);
        let (collection, events) = process.start(&SessionClock::start());
        let mut driven = DrivenEvents::new(events);
        let is_all_read = wait_until(|| process.read_byte_count() == length);
        process.set_usage(ProcessUsage { private_bytes: 2_000, processor_time: Duration::ZERO });
        let read = driven.until(|event| matches!(event, ProcessDiagnosticsEvent::UsageMeasured(usage) if usage.private_bytes == 2_000));

        // Act
        drop(collection);

        // Assert
        driven.read_rest();
        assert!(is_all_read && read.last().is_some_and(is_usage), "after {length} bytes: {read:?}");
        assert!(wait_until(|| process.user_count() == 1), "after {length} bytes, {} users are left", process.user_count());
    }
}

/// Covers DIAGTOOLS-114 and DIAGTOOLS-144: exceptions whose texts have no end, or whose lengths reach beyond what was sent, end the exceptions with a reason,
/// none of them is told, and memory and processor go on.
#[test]
fn start_when_an_exception_makes_no_sense_should_report_it_once_and_go_on_with_memory() {
    // Arrange
    let trace = || FakeTrace::new(0, 1_000).with_exception_kind();
    let exception = |payload: Vec<u8>| trace().with_events(&[FakeTraceEvent { payload, ..FakeTraceEvent::exception(1, "", "") }]).into_answer();
    let type_name = [text_without_end("System.FormatException"), vec![0, 0]].concat();
    let block_with = |rest: &[u8]| trace().with_object("EventBlock", &[&[20, 0, 1, 0][..], &[0; 16], rest].concat()).into_answer();
    let largest_number = [&[0xFF; 9][..], &[1]].concat();
    let cases = [
        ("no fields", exception(Vec::new())),
        ("a type without an end", exception(text_without_end("System.FormatException"))),
        ("a message without an end", exception([type_name.clone(), text_without_end("no number")].concat())),
        ("half a character", exception([type_name.as_slice(), &[65]].concat())),
        ("a type without an end, as long as a block may be", exception(vec![65; 60_000])),
        ("fields of the largest length", block_with(&[&[0b1000_0001, 11, 0][..], &largest_number].concat())),
        ("lengths that add up beyond the block", block_with(&[&[0b1000_0001, 11, 0, 2, 0, 0][..], &[0b1000_0000, 0], &largest_number].concat())),
        ("a block that is larger than any", trace().with_object_of_size("EventBlock", i32::MAX, &[0; 64]).into_answer()),
    ];

    for (case, bytes) in cases {
        let process = FakeMeasuredProcess::with_answers([FakeRuntimeAnswer::Sends(bytes)]);

        // Act
        let (collection, events) = process.start_for_exceptions(&SessionClock::start());

        // Assert
        let mut driven = DrivenEvents::new(events);
        let mut read = driven.until(|event| matches!(event, ProcessDiagnosticsEvent::SourceFailed { .. }));
        let later = driven.until(is_usage);
        let goes_on = later.iter().any(is_usage);
        drop(collection);
        read.extend(later);
        read.extend(driven.read_rest());
        let failed = failures(&read);
        assert!(matches!(failed.as_slice(), [(DiagnosticSource::Exceptions, ProcessDiagnosticsError::Unreadable { .. })]), "case: {case}, {failed:?}");
        assert!(goes_on && exceptions(&read).is_empty(), "case: {case}, {read:?}");
    }
}

/// Covers DIAGTOOLS-122 and DIAGTOOLS-139 with DIAGTOOLS-142: why the runtime is no longer listened to is told to everybody, so it does not repeat what the
/// program sent.
#[test]
fn start_when_nonsense_holds_words_should_not_repeat_them_in_the_reason() {
    // Arrange
    let trace = || FakeTrace::new(0, 1_000);
    let cut_off = FakeTraceEvent { payload: text_without_end(SECRET), ..FakeTraceEvent::exception(1, "", "") };
    let cases = [
        ("the name of an object", trace().with_object(SECRET, &[]).into_answer()),
        ("the text of an exception", trace().with_exception_kind().with_events(&[cut_off]).into_answer()),
        ("the place of the answer", format!("{SECRET} {SECRET} {SECRET} {SECRET}").into_bytes()),
        ("the place of the stream", trace().into_answer()[..28].iter().copied().chain(SECRET.repeat(20).into_bytes()).collect()),
    ];

    for (case, bytes) in cases {
        let process = FakeMeasuredProcess::with_answers([FakeRuntimeAnswer::Sends(bytes)]);

        // Act
        let (_collection, events) = process.start_for_exceptions(&SessionClock::start());

        // Assert
        let read = DrivenEvents::new(events).until(|event| matches!(event, ProcessDiagnosticsEvent::SourceFailed { .. }));
        let told: Vec<String> = failures(&read).into_iter().map(|(_, error)| format!("{error} {error:?}")).collect();
        assert_eq!(told.len(), 1, "case: {case}, {read:?}");
        assert!(!told.concat().to_lowercase().contains(&SECRET.to_lowercase()), "case: {case}, {told:?}");
    }
}

/// Covers DIAGTOOLS-114 and DIAGTOOLS-145: exceptions with times that go backwards or lie at the limits of what can be written get a time of the session, or
/// end the exceptions as nonsense.
#[test]
fn start_when_times_are_impossible_should_tell_only_times_of_the_session() {
    // Arrange
    let clocks = [(0, 1), (0, 1_000), (0, i64::MAX), (i64::MIN, 1), (i64::MAX, 1), (i64::MIN, i64::MAX)];
    let orders = [[3_000, 2_000, 1_000], [i64::MAX, 0, i64::MIN], [i64::MIN, i64::MAX, i64::MIN], [-1, -2, -3]];

    for (sync_ticks, frequency) in clocks {
        for ticks in orders {
            let events = ticks.map(|time| FakeTraceEvent::exception(time, "System.FormatException", &time.to_string()));
            let trace = FakeTrace::new(sync_ticks, frequency).with_exception_kind().with_events(&events);
            let process = FakeMeasuredProcess::with_answers([FakeRuntimeAnswer::Sends(trace.into_answer())]);
            let clock = SessionClock::start();
            let last = ticks[2].to_string();

            // Act
            let (_collection, waiting) = process.start_for_exceptions(&clock);

            // Assert
            let read = DrivenEvents::new(waiting).until(|event| match event {
                ProcessDiagnosticsEvent::ExceptionThrown(thrown) => thrown.message == last,
                ProcessDiagnosticsEvent::SourceFailed { .. } => true,
                ProcessDiagnosticsEvent::UsageMeasured(_) | ProcessDiagnosticsEvent::GarbageCollected(_) => false,
            });
            let now = clock.session_time();
            let case = format!("a clock from {sync_ticks} with {frequency} ticks a second, {ticks:?}");
            assert!(!exceptions(&read).is_empty() || !failures(&read).is_empty(), "case: {case}, {read:?}");
            assert!(exceptions(&read).iter().all(|thrown| thrown.time <= now), "case: {case}, {read:?}");
        }
    }
}

/// Covers DIAGTOOLS-110, DIAGTOOLS-113 and DIAGTOOLS-114: a program that throws millions of exceptions without an end fills no more than the limited room when
/// nobody reads, memory and processor go on meanwhile, and the end of the session ends all of it.
#[test]
fn start_when_the_program_throws_without_an_end_should_stay_limited_and_go_on_with_memory() {
    // Arrange
    let thrown: Vec<FakeTraceEvent> = (0..1_000).map(|ticks| FakeTraceEvent::exception(ticks, "System.FormatException", "no number")).collect();
    let (first, again) = FakeTrace::new(0, 1_000).with_exception_kind().into_endless_answer(&thrown);
    let enough = again.len() * ProcessDiagnosticsEvents::MAXIMUM_WAITING / thrown.len() * 3;
    let process = FakeMeasuredProcess::with_answers([FakeRuntimeAnswer::SendsWithoutEnd(first, again)]);

    // Act
    let (collection, waiting) = process.start_for_exceptions(&SessionClock::start());

    // Assert
    let has_filled = wait_until(|| process.read_byte_count() > enough);
    let mut driven = DrivenEvents::new(waiting);
    let batch = driven.next_batch().unwrap_or_default();
    process.set_usage(ProcessUsage { private_bytes: 2_000, processor_time: Duration::from_secs(1) });
    let read = driven.until(|event| matches!(event, ProcessDiagnosticsEvent::UsageMeasured(usage) if usage.private_bytes == 2_000));
    drop(collection);
    let rest = driven.read_rest();
    assert!(has_filled, "only {} bytes were read", process.read_byte_count());
    assert!(batch.len() <= ProcessDiagnosticsEvents::MAXIMUM_WAITING + 2 && !exceptions(&batch).is_empty(), "{} events", batch.len());
    assert!(read.iter().any(is_usage));
    assert_eq!((failures(&batch), failures(&read), failures(&rest)), (Vec::new(), Vec::new(), Vec::new()));
    assert!(wait_until(|| process.user_count() == 1), "{} users are left", process.user_count());
}

/// Covers MEMPROF-116: an event whose fields do not fit into it ends the snapshot, and no memory is taken for what it only claims to have.
#[test]
fn start_when_an_event_of_the_heap_is_not_whole_should_say_that_it_makes_no_sense() {
    // Arrange
    let fields = |index: u32, count: u32, rest: &[u8]| [&index.to_le_bytes()[..], &count.to_le_bytes(), &[9, 0], rest].concat();
    let type_fields = |count: u32, rest: &[u8]| [&count.to_le_bytes()[..], &[9, 0], rest].concat();
    let cases = [
        ("objects without anything", 18, Vec::new()),
        ("as many objects as a number can say", 18, fields(2, u32::MAX, &[0; 32])),
        ("an object that is cut off", 18, fields(2, 1, &[0; 31])),
        ("as many references as a number can say", 19, fields(2, u32::MAX, &[0; 12])),
        ("a reference that is cut off", 19, fields(2, 2, &[0; 23])),
        ("as many roots as a number can say", 16, fields(1, u32::MAX, &[1; 21])),
        ("as many pairs as a number can say", 17, fields(1, u32::MAX, &[1; 24])),
        ("as many types as a number can say", 15, type_fields(u32::MAX, &[0; 31])),
        ("a type whose name has no end", 15, type_fields(1, &[1; 200])),
        ("a type with too many type parameters", 15, type_fields(1, &[&[0; 27][..], &u32::MAX.to_le_bytes()].concat())),
        ("as many static fields as a number can say", 38, [&u32::MAX.to_le_bytes()[..], &[0; 40]].concat()),
        ("a stretch that is cut off", 23, vec![0; 8]),
    ];

    for (case, event, payload) in cases {
        // Act
        let result = take(&FakeHeapRuntime::telling(&FakeHeapStep::small_heap_with(&[FakeHeapStep::Event(event, payload)], FakeHeapStep::is_collection_end)));

        // Assert
        let is_expected = matches!(result, Err(HeapSnapshotError::Runtime { error: ProcessDiagnosticsError::Unreadable { .. } }));
        assert!(is_expected, "case: {case}, {result:?}");
    }
}

/// Covers MEMPROF-116: what is no stream of events, or one of a computer that does not exist.
#[test]
fn start_when_the_stream_of_the_heap_makes_no_sense_should_say_so() {
    // Arrange
    let small_heap = |address_length| FakeHeapTrace::new(address_length).with_steps(&FakeHeapStep::small_heap()).into_bytes();
    let with_empty_part = |name| FakeHeapRuntime::telling(&FakeHeapStep::small_heap_with(&[FakeHeapStep::EmptyPart(name, 0)], FakeHeapStep::is_collection_end));
    let cases = [
        ("random bytes in the place of the answer", FakeHeapRuntime::answering_with(vec![0xA5; 4_096])),
        ("no stream behind the answer", FakeHeapRuntime::sending(vec![0; 4_096])),
        ("addresses of no bytes", FakeHeapRuntime::sending(small_heap(0))),
        ("addresses of 5 bytes", FakeHeapRuntime::sending(small_heap(5))),
        ("addresses of 255 bytes", FakeHeapRuntime::sending(small_heap(255))),
        ("an unknown object", with_empty_part("Surprise")),
        ("a sequence point that is cut off", with_empty_part("SPBlock")),
    ];

    for (case, runtime) in cases {
        // Act
        let result = take(&runtime);

        // Assert
        let is_expected = matches!(result, Err(HeapSnapshotError::Runtime { error: ProcessDiagnosticsError::Unreadable { .. } }));
        assert!(is_expected, "case: {case}, {result:?}");
    }
}

/// Covers MEMPROF-124: each limit ends the snapshot with an error that names it, also when the runtime only claims to have so much.
#[test]
fn start_when_the_heap_passes_a_limit_should_name_the_limit() {
    // Arrange
    let telling = |added: &[FakeHeapStep]| FakeHeapRuntime::telling(&FakeHeapStep::small_heap_with(added, FakeHeapStep::is_collection_end));
    let small_heap = || telling(&[]);
    let claiming = |reference_count| ToldObject { reference_count, ..FakeHeapStep::small_heap_objects()[0] };
    let mut types = FakeHeapStep::small_heap().into_iter().find_map(|step| if let FakeHeapStep::Types(types) = step { Some(types) } else { None });
    for told in types.iter_mut().flatten() {
        told.name = "x".repeat(4_097);
    }
    let too_long = FakeHeapStep::Types(types.expect("the small heap has types"));
    let one_more = FakeHeapStep::References(2, vec![ObjectAddress::new(0x2000)]);
    let cases = [
        ("more objects", small_heap().with_maximum(HeapSnapshotLimit::Objects, 2), HeapSnapshotLimit::Objects),
        ("more references are announced", small_heap().with_maximum(HeapSnapshotLimit::References, 2), HeapSnapshotLimit::References),
        ("more references come", telling(&[one_more]).with_maximum(HeapSnapshotLimit::References, 3), HeapSnapshotLimit::References),
        ("one object has too many", telling(&[FakeHeapStep::Objects(2, vec![claiming(4_000_000_001)])]), HeapSnapshotLimit::References),
        ("a sum that no number can hold", telling(&[FakeHeapStep::Objects(2, vec![claiming(u64::MAX); 2])]), HeapSnapshotLimit::References),
        ("more types", small_heap().with_maximum(HeapSnapshotLimit::Types, 3), HeapSnapshotLimit::Types),
        ("a longer name", telling(&[too_long]), HeapSnapshotLimit::NameLength),
        ("a larger block", telling(&[FakeHeapStep::EmptyPart("EventBlock", 4 * 1024 * 1024 + 1)]), HeapSnapshotLimit::BlockSize),
        ("a block of 2 GB", telling(&[FakeHeapStep::EmptyPart("EventBlock", i32::MAX)]), HeapSnapshotLimit::BlockSize),
    ];

    for (case, runtime, limit) in cases {
        // Act
        let result = take(&runtime);

        // Assert
        assert_eq!(result.expect_err(case), HeapSnapshotError::LimitExceeded { limit }, "case: {case}");
    }
}

/// Covers MEMPROF-033: a clock that jumps does no harm to the snapshot.
#[test]
fn start_when_the_clock_of_the_runtime_jumps_should_finish() {
    for (stopped_at, resumed_at) in [(i64::MIN, i64::MAX), (i64::MAX, i64::MIN), (900, 100), (0, i64::MAX)] {
        // Arrange
        let mut steps = FakeHeapStep::small_heap();
        steps.insert(1, FakeHeapStep::At(stopped_at));
        let resumed = steps.iter().position(|step| *step == FakeHeapStep::Resumed).expect("the threads go on");
        steps.insert(resumed, FakeHeapStep::At(resumed_at));

        // Act
        let result = take(&FakeHeapRuntime::telling(&steps));

        // Assert
        assert_eq!(result.expect("the heap is told completely").object_count, 3, "from {stopped_at} to {resumed_at}");
    }
}

/// Covers MEMPROF-116: the file lies in a folder that other programs can write to, so it is not believed either.
#[test]
fn next_block_when_the_file_was_shortened_should_return_an_error() {
    for kept_part in [0, 1, 2, 3] {
        // Arrange
        let (_folder, path) = place();
        let (_capture, events) = FakeHeapRuntime::telling(&FakeHeapStep::small_heap()).start(&SessionClock::start(), path.clone());
        let heap = DrivenHeapSnapshot::new(events).outcome().expect("nobody cancels the snapshot").expect("the heap is told completely");
        let bytes = fs::read(&path).expect("the file can be read");
        if fs::write(&path, &bytes[..bytes.len() * kept_part / 4]).is_err() {
            // Nobody can shorten a file that is kept locked, which is as good.
            continue;
        }

        // Act
        let result = read_to_end(&heap);

        // Assert
        assert!(matches!(result, Err(HeapSnapshotError::FileFailed { .. })), "{kept_part} of 4 parts: {result:?}");
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    /// Covers MEMPROF-116 and MEMPROF-124: whatever bytes are wrong and wherever the stream ends, the snapshot ends without a panic, and has a file only when
    /// it is finished.
    #[test]
    fn start_when_bytes_of_the_stream_are_changed_should_always_end(
        changes in collection::vec((any::<prop::sample::Index>(), any::<u8>()), 0..4),
        end in any::<prop::sample::Index>(),
        is_cut_off in any::<bool>(),
    ) {
        // Arrange
        let mut stream = FakeHeapTrace::new(8).with_steps(&FakeHeapStep::small_heap()).into_bytes();
        for (place, byte) in changes {
            let place = place.index(stream.len());
            stream[place] = byte;
        }
        if is_cut_off {
            stream.truncate(end.index(stream.len()));
        }

        // Act
        let result = take(&FakeHeapRuntime::closing_after(stream));

        // Assert
        // That a finished snapshot can be read and a failed one leaves no file was checked already.
        if let Err(error) = result {
            prop_assert!(!error.to_string().is_empty());
        }
    }
}
