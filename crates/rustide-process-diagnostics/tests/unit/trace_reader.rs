//! Unit tests for [`TraceReader`].

use std::time::Duration;

use proptest::{collection::vec, prelude::*};

use crate::{
    CollectedGeneration,
    fixtures::{FakeTrace, FakeTraceEvent},
    trace_end::TraceEnd,
    trace_reader::{MAXIMUM_BLOCK_SIZE, MAXIMUM_KINDS, StartedCollection, TraceReader},
};

/// The name of the runtime's own provider of events.
const RUNTIME_PROVIDER: &str = "Microsoft-Windows-DotNETRuntime";

/// Reads `bytes` in pieces of `piece` bytes to the end, and returns the collections with why the stream ended.
fn read_all(bytes: &[u8], piece: usize) -> (Vec<StartedCollection>, TraceEnd) {
    let mut rest = bytes;
    let mut reader = TraceReader::new(move |buffer: &mut [u8]| {
        let count = rest.len().min(piece).min(buffer.len());
        if count == 0 {
            return Err(TraceEnd::Closed);
        }
        let (now, later) = rest.split_at(count);
        buffer[..count].copy_from_slice(now);
        rest = later;
        Ok(count)
    });
    let mut collections = Vec::new();
    loop {
        match reader.next_object() {
            Ok(found) => collections.extend(found),
            Err(end) => return (collections, end),
        }
    }
}

/// Returns the stream of a runtime that began at 5,000 ms and tells of three collections.
fn three_collections() -> FakeTrace {
    let events = [FakeTraceEvent::collection(5_000, 1, 0), FakeTraceEvent::collection(5_250, 2, 1), FakeTraceEvent::collection(7_000, 3, 2)];
    FakeTrace::new(5_000, 1_000).with_collection_kind().with_events(&events)
}

/// Covers DIAGTOOLS-043.
#[test]
fn next_object_when_the_runtime_tells_of_collections_should_return_their_times_and_generations() {
    // Arrange
    let bytes = three_collections().ended().into_bytes();

    for piece in [1, 7, 100_000] {
        // Act
        let (collections, end) = read_all(&bytes, piece);

        // Assert
        let found: Vec<(u64, u32, u32)> = collections
            .iter()
            .map(|started| {
                (started.since_start.as_secs() * 1_000 + u64::from(started.since_start.subsec_millis()), started.number, started.generation.number())
            })
            .collect();
        assert_eq!(found, [(0, 1, 0), (250, 2, 1), (2_000, 3, 2)], "pieces of {piece}");
        assert_eq!(end, TraceEnd::Finished);
    }
}

#[test]
fn next_object_when_other_events_and_objects_come_should_step_over_them() {
    // Arrange
    let other = FakeTraceEvent { kind: 8, ticks: 10, payload: vec![0xFF; 300] };
    let bytes = FakeTrace::new(0, 1_000)
        .with_object("StackBlock", &[1; 13])
        .with_collection_kind()
        .with_kind(8, RUNTIME_PROVIDER, 2, 1)
        .with_kind(9, "Somebody-Else", 1, 2)
        .with_object("SPBlock", &[0; 12])
        .with_events(&[other.clone(), FakeTraceEvent { kind: 9, ..other }, FakeTraceEvent::collection(20, 4, 1)])
        .into_bytes();

    // Act
    let (collections, end) = read_all(&bytes, 100);

    // Assert
    let expected = StartedCollection { since_start: Duration::from_millis(20), number: 4, generation: CollectedGeneration::One };
    assert_eq!(collections, [expected]);
    assert_eq!(end, TraceEnd::Closed);
}

#[test]
fn next_object_when_a_collection_is_older_than_the_stream_should_place_it_at_the_start() {
    // Arrange
    let bytes = FakeTrace::new(5_000, 1_000).with_collection_kind().with_events(&[FakeTraceEvent::collection(4_000, 1, 0)]).into_bytes();

    // Act
    let (collections, _) = read_all(&bytes, 100);

    // Assert
    assert_eq!(collections.first().map(|started| started.since_start), Some(Duration::ZERO));
}

#[test]
fn next_object_when_the_stream_makes_no_sense_should_end_as_unreadable() {
    // Arrange
    let start = || FakeTrace::new(0, 1_000);
    let too_large = i32::try_from(MAXIMUM_BLOCK_SIZE).expect("the size fits") + 1;
    let block_with = |rest: &[u8]| [&[20, 0, 1, 0][..], &[0; 16], rest].concat();
    let cases = [
        ("no trace", vec![0; 64]),
        ("a clock that stands still", FakeTrace::new(0, 0).into_bytes()),
        ("a clock that runs backwards", FakeTrace::new(0, -1).into_bytes()),
        ("an unknown object", start().with_object("Surprise", &[]).into_bytes()),
        ("a second beginning", start().with_bytes(&FakeTrace::new(0, 1).into_bytes()[32..]).into_bytes()),
        ("a name without end", start().with_bytes(&[5, 5, 1, 2, 0, 0, 0, 2, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0x7F]).into_bytes()),
        ("a name of negative length", start().with_bytes(&[5, 5, 1, 2, 0, 0, 0, 2, 0, 0, 0, 0xFF, 0xFF, 0xFF, 0xFF]).into_bytes()),
        ("a later format", start().with_bytes(&[5, 5, 1, 9, 0, 0, 0, 9, 0, 0, 0, 10, 0, 0, 0]).with_bytes(b"EventBlock\x06").into_bytes()),
        ("a negative size", start().with_object_of_size("EventBlock", -1, &[]).into_bytes()),
        ("a size past the limit", start().with_object_of_size("EventBlock", too_large, &[]).into_bytes()),
        ("no end of the object", start().with_object_of_size("StackBlock", 1, &[0, 0]).into_bytes()),
        ("a block without a header", start().with_object("EventBlock", &[1]).into_bytes()),
        ("a header that is too short", start().with_object("EventBlock", &[4, 0, 1, 0]).into_bytes()),
        ("a header longer than its block", start().with_object("EventBlock", &[0xFF, 0xFF, 1, 0, 0]).into_bytes()),
        ("events that are not compressed", start().with_object("EventBlock", &[&[20, 0, 0, 0][..], &[0; 16]].concat()).into_bytes()),
        ("an event that is cut off", start().with_object("EventBlock", &block_with(&[0b1000_0000, 0])).into_bytes()),
        ("fields past the end", start().with_object("EventBlock", &block_with(&[0b1000_0000, 0, 0xFF, 0xFF, 0x03])).into_bytes()),
        ("a number without end", start().with_object("EventBlock", &block_with(&[1, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF])).into_bytes()),
        ("a description that is cut off", start().with_object("MetadataBlock", &block_with(&[0b1000_0000, 0, 5, 1, 0, 0, 0, 65])).into_bytes()),
        ("a fourth generation", start().with_collection_kind().with_events(&[FakeTraceEvent::collection(1, 1, 3)]).into_bytes()),
        (
            "a collection without a generation",
            start().with_collection_kind().with_events(&[FakeTraceEvent { payload: vec![0; 7], ..FakeTraceEvent::collection(1, 1, 0) }]).into_bytes(),
        ),
    ];

    for (case, bytes) in cases {
        // Act
        let (collections, end) = read_all(&bytes, 100);

        // Assert
        assert!(matches!(end, TraceEnd::Unreadable(_)), "case: {case}, {end:?}");
        assert_eq!(collections, [], "case: {case}");
    }
}

#[test]
fn next_object_when_kinds_are_described_without_end_should_stop_at_the_limit() {
    // Arrange
    let trace_with = |count: usize| {
        let numbers = 1..=u32::try_from(count).expect("the count fits");
        numbers.fold(FakeTrace::new(0, 1_000), |trace, kind| trace.with_kind(kind, RUNTIME_PROVIDER, 1, 2)).into_bytes()
    };

    // Act
    let ends = [MAXIMUM_KINDS, MAXIMUM_KINDS + 1].map(|count| read_all(&trace_with(count), 100_000).1);

    // Assert
    assert_eq!(ends[0], TraceEnd::Closed);
    assert!(matches!(ends[1], TraceEnd::Unreadable(_)), "{:?}", ends[1]);
}

#[test]
fn next_object_when_a_kind_is_described_again_as_another_event_should_no_longer_take_it_for_a_collection() {
    // Arrange
    let bytes = FakeTrace::new(0, 1_000)
        .with_collection_kind()
        .with_kind(FakeTrace::COLLECTION_KIND, RUNTIME_PROVIDER, 2, 1)
        .with_events(&[FakeTraceEvent::collection(1, 1, 0)])
        .into_bytes();

    // Act
    let (collections, end) = read_all(&bytes, 100);

    // Assert
    assert_eq!((collections, end), (Vec::new(), TraceEnd::Closed));
}

#[test]
fn next_object_when_times_are_at_their_limits_should_still_return_the_collection() {
    // Arrange
    let bytes = FakeTrace::new(i64::MIN, 1).with_collection_kind().with_events(&[FakeTraceEvent::collection(i64::MAX, 1, 0)]).into_bytes();

    // Act
    let (collections, _) = read_all(&bytes, 100);

    // Assert
    assert_eq!(collections.first().map(|started| started.since_start), Some(Duration::from_secs(u64::MAX)));
}

proptest! {
    #[test]
    fn next_object_when_the_stream_is_cut_off_anywhere_should_end_as_closed(length in 0..=512_usize) {
        // Arrange
        let bytes = three_collections().into_bytes();
        let cut = bytes.get(..length).unwrap_or(&bytes);

        // Act
        let (collections, end) = read_all(cut, 13);

        // Assert
        prop_assert!(collections.len() == 3 || cut.len() < bytes.len());
        prop_assert_eq!(end, TraceEnd::Closed);
    }

    #[test]
    fn next_object_when_bytes_are_changed_should_come_to_an_end(changes in vec((0..=511_usize, any::<u8>()), 1..=8)) {
        // Arrange
        let mut bytes = three_collections().ended().into_bytes();
        for (place, value) in changes {
            if let Some(byte) = bytes.get_mut(place) {
                *byte = value;
            }
        }

        // Act
        let (collections, _) = read_all(&bytes, 100);

        // Assert
        prop_assert!(collections.len() <= bytes.len());
    }

    #[test]
    fn next_object_when_events_are_random_should_come_to_an_end(content in vec(any::<u8>(), 0..=256)) {
        // Arrange
        let block = [&[20, 0, 1, 0][..], &[0; 16], &content].concat();
        let bytes = FakeTrace::new(0, 1_000).with_collection_kind().with_object("MetadataBlock", &block).with_object("EventBlock", &block).into_bytes();

        // Act
        let (collections, _) = read_all(&bytes, 100);

        // Assert
        prop_assert!(collections.len() <= content.len());
    }
}
