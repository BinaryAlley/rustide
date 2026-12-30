//! Unit tests for [`AllocationTelling`].

use std::{slice, time::Duration};

use crate::{
    RuntimeTypeId, ToldAllocations,
    allocation_telling::{AllocationTelling, MAXIMUM_CALLS, bytes_of_random_sample},
    fixtures::{FakeAllocationTrace, FakeTrace, FakeTraceEvent, NumberedTraceEvent},
    trace_end::TraceEnd,
    trace_object_reader::TraceObjectReader,
};

/// A type that is allocated.
const ORDER: (u64, &str) = (0x100, "Shop.Order");

/// Takes in all of `trace`, and returns what holds it, with why it has ended.
fn take_all(trace: FakeTrace) -> (AllocationTelling, TraceEnd) {
    let bytes = trace.into_bytes();
    let mut rest = bytes.as_slice();
    let mut reader = TraceObjectReader::new(move |buffer: &mut [u8]| {
        let (now, later) = rest.split_at(rest.len().min(buffer.len()));
        buffer[..now.len()].copy_from_slice(now);
        rest = later;
        if now.is_empty() { Err(TraceEnd::Closed) } else { Ok(now.len()) }
    });
    let mut telling = AllocationTelling::default();
    loop {
        if let Err(end) = reader.next_object().and_then(|object| telling.take(&object)) {
            return (telling, end);
        }
    }
}

/// Returns what `telling` has told, with the times as they are in the stream.
fn told(telling: &mut AllocationTelling) -> ToldAllocations {
    telling.take_told(|since_start| since_start)
}

/// Returns the stream of `events` after a stack that they all have.
fn with_stack(calls: &[u64], events: &[FakeTraceEvent]) -> FakeTrace {
    FakeAllocationTrace::begin().with_object("StackBlock", &FakeAllocationTrace::stacks(FakeTrace::STACK_ID, &[calls])).with_events(events)
}

/// Covers MEMPROF-097: a sample has its type, its bytes, its thread, its time and its calls.
#[test]
fn take_when_something_was_allocated_should_tell_everything_about_it() {
    // Arrange
    let events = [FakeAllocationTrace::regular(250, ORDER, 100_000), FakeAllocationTrace::regular(500, ORDER, 120_000)];

    // Act
    let (mut telling, _) = take_all(with_stack(&[0x1001, 0x2001], &events));
    let told = told(&mut telling);

    // Assert
    assert_eq!(told.types.iter().map(|allocated| (allocated.id, allocated.name.as_str())).collect::<Vec<_>>(), [(RuntimeTypeId::new(0x100), "Shop.Order")]);
    assert_eq!(told.stacks, [[0x1000, 0x2000]], "both have the same calls, each at the byte before the one where it goes on");
    let samples = told.samples.iter().map(|sample| (sample.time, sample.bytes, sample.thread_id, sample.stack));
    let expected = [250, 500].map(Duration::from_millis).into_iter().zip([100_000, 120_000]).map(|(time, bytes)| (time, bytes, FakeTrace::THREAD_ID, Some(0)));
    assert!(samples.eq(expected), "{:?}", told.samples);
    assert_eq!(told.lost_count, 0);
}

/// Covers MEMPROF-091: as soon as one sample was chosen at random, only such samples count, and it is told once that the others are void.
#[test]
fn take_when_a_sample_was_chosen_at_random_should_drop_the_others() {
    // Arrange
    let events = [
        FakeAllocationTrace::regular(1, ORDER, 100_000),
        FakeAllocationTrace::random(2, ORDER, 1_000_000),
        FakeAllocationTrace::regular(3, ORDER, 100_000),
        FakeAllocationTrace::random(4, ORDER, 1_000_000),
    ];

    // Act
    let (mut telling, _) = take_all(with_stack(&[0x1001], &events));
    let changes = [telling.take_change(), telling.take_change()];
    let told = told(&mut telling);

    // Assert
    assert_eq!(changes, [true, false]);
    assert_eq!(told.samples.iter().map(|sample| sample.time.as_millis()).collect::<Vec<_>>(), [2, 4]);
    assert!(told.samples.iter().all(|sample| sample.stack == Some(0)) && told.stacks.len() == 1, "{told:?}");
    assert_eq!(told.types.len(), 1, "a type is told once");
}

/// Covers MEMPROF-091: a small object stands for about as many bytes as lie between two samples, and a very large one only for itself.
#[test]
fn bytes_of_random_sample_when_the_object_grows_should_go_from_the_interval_to_the_size() {
    // Arrange
    let sizes = [24, 1_000, 102_400, 10_000_000, u64::from(u32::MAX), u64::MAX];

    // Act
    let bytes = sizes.map(bytes_of_random_sample);

    // Assert
    assert!((102_300..102_600).contains(&bytes[0]), "{bytes:?}");
    assert!(bytes.is_sorted(), "{bytes:?}");
    assert!(bytes.iter().zip(sizes).all(|(bytes, size)| *bytes >= size), "{bytes:?}");
    assert_eq!(bytes[3..], sizes[3..]);
    assert_eq!(bytes_of_random_sample(0), 0);
}

/// Covers MEMPROF-097: what the runtime could not send is counted, between two events and up to a sequence point, and each only once.
#[test]
fn take_when_events_are_missing_should_count_them() {
    // Arrange
    let numbered = |number| NumberedTraceEvent { thread_id: 7, number, event: FakeAllocationTrace::regular(1, ORDER, 100_000) };
    let trace = FakeAllocationTrace::begin()
        .with_numbered_events(&[numbered(1), numbered(5)])
        .with_sequence_point(&[(7, 7), (8, 2)])
        .with_numbered_events(&[numbered(8)])
        .with_sequence_point(&[(7, 8), (8, 2)]);

    // Act
    let (mut telling, end) = take_all(trace);
    let told = told(&mut telling);

    // Assert
    assert_eq!(end, TraceEnd::Closed, "the stream goes on");
    assert_eq!(told.samples.len(), 3);
    assert_eq!(told.lost_count, 3 + 2 + 2);
}

/// Covers MEMPROF-097: the numbers of stacks count only until the next sequence point, and a sample whose stack is not there has none.
#[test]
fn take_when_a_sequence_point_comes_should_forget_the_stacks() {
    // Arrange
    let event = FakeAllocationTrace::regular(1, ORDER, 100_000);
    let trace = with_stack(&[0x1001], slice::from_ref(&event)).with_sequence_point(&[]).with_events(slice::from_ref(&event));

    // Act
    let (mut telling, _) = take_all(trace);
    let told = told(&mut telling);

    // Assert
    assert_eq!(told.samples.iter().map(|sample| sample.stack).collect::<Vec<_>>(), [Some(0), None]);
}

/// Covers MEMPROF-097: of a stack without end the calls nearest to the allocation are kept.
#[test]
fn take_when_a_stack_is_very_deep_should_keep_the_nearest_calls() {
    // Arrange
    let calls: Vec<u64> = (1..=2_000).collect();

    // Act
    let (mut telling, _) = take_all(with_stack(&calls, &[FakeAllocationTrace::regular(1, ORDER, 1)]));
    let told = told(&mut telling);

    // Assert
    assert_eq!(told.stacks[0].len(), MAXIMUM_CALLS);
    assert_eq!(told.stacks[0][0], 0);
}

/// Covers MEMPROF-124: streams that say something impossible end, and nothing panics.
#[test]
fn take_when_the_stream_makes_no_sense_should_say_so() {
    // Arrange
    let cut_event = FakeTraceEvent { kind: FakeAllocationTrace::RANDOM_KIND, ticks: 1, payload: vec![0; 9] };
    let cases = [
        ("a stack that is longer than its block", FakeAllocationTrace::begin().with_object("StackBlock", &[1, 0, 0, 0, 1, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF])),
        ("more stacks than the block has", FakeAllocationTrace::begin().with_object("StackBlock", &[0xFF; 8])),
        ("a sample that is cut off", FakeAllocationTrace::begin().with_events(&[cut_event])),
        ("a sequence point that is cut off", FakeAllocationTrace::begin().with_object("SPBlock", &[0; 9])),
        ("addresses of six bytes", FakeAllocationTrace::begin_with(6)),
    ];

    for (case, trace) in cases {
        // Act
        let (_, end) = take_all(trace);

        // Assert
        assert!(matches!(end, TraceEnd::Unreadable(_)), "case: {case}: {end:?}");
    }
}
