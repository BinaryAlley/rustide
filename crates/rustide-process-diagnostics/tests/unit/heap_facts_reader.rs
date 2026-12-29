//! Unit tests for [`HeapFactsReader`].

use proptest::{collection::vec, prelude::*};

use super::*;
use crate::{
    fixtures::{FakeTrace, FakeTraceEvent},
    trace_reader::TraceReader,
};

/// Returns what a runtime that sends `events` tells of its heap.
fn facts_of(events: &[FakeTraceEvent]) -> Vec<(Duration, HeapFact)> {
    let bytes = FakeTrace::new(0, 1_000).with_heap_kinds().with_events(events).ended().into_bytes();
    let mut rest = bytes.as_slice();
    let mut reader = TraceReader::new(move |buffer: &mut [u8]| {
        let (now, later) = rest.split_at(rest.len().min(buffer.len()));
        buffer[..now.len()].copy_from_slice(now);
        rest = later;
        if now.is_empty() { Err(TraceEnd::Closed) } else { Ok(now.len()) }
    })
    .telling_heap();
    while reader.next_object().is_ok() {}
    reader.take_heap_facts()
}

/// Covers MEMPROF-023: the sizes of the parts of the heap come with each collection, with the large and the pinned objects apart.
#[test]
fn read_when_the_sizes_are_told_should_return_each_part() {
    // Act
    let facts = facts_of(&[FakeTraceEvent::heap_sizes(20, [100, 200, 300, 400, 500])]);

    // Assert
    let expected = HeapSizes { generations: [100, 200, 300], large: 400, pinned: 500 };
    assert_eq!(facts, [(Duration::from_millis(20), HeapFact::Measured(expected))]);
}

/// Covers MEMPROF-021: a collection takes from its start to its end, and one without a start tells nothing.
#[test]
fn read_when_a_collection_ends_should_say_how_long_it_took() {
    // Act
    let facts = facts_of(&[FakeTraceEvent::collection(10, 5, 2), FakeTraceEvent::collection_end(35, 5), FakeTraceEvent::collection_end(40, 6)]);

    // Assert
    let ended = EndedCollection { number: 5, took: Duration::from_millis(25), is_background: false };
    assert_eq!(facts, [(Duration::from_millis(35), HeapFact::Ended(ended))]);
}

/// Covers MEMPROF-023: the counters tell what is allocated between two collections, and the sizes before the first one. Other counters are ignored.
#[test]
fn read_when_counters_are_told_should_return_those_of_the_heap() {
    // Act
    let events =
        [("alloc-rate", 1_024.0), ("cpu-usage", 3.0), ("gen-0-size", 10.0), ("loh-size", 20.0)].map(|(name, value)| FakeTraceEvent::counter(5, name, value));
    let facts: Vec<HeapFact> = facts_of(&events).into_iter().map(|(_, fact)| fact).collect();

    // Assert
    let first = HeapSizes { generations: [10, 0, 0], ..HeapSizes::default() };
    assert_eq!(facts, [HeapFact::Allocated(1_024), HeapFact::Counted(first), HeapFact::Counted(HeapSizes { large: 20, ..first })]);
}

/// Covers MEMPROF-029, MEMPROF-124: a size that cannot be true is left out.
#[test]
fn read_when_a_size_makes_no_sense_should_leave_it_out() {
    let wrong = [f64::NAN, f64::INFINITY, -1.0, 1e300].map(|value| FakeTraceEvent::counter(5, "alloc-rate", value));

    // Act
    let (counted, measured) = (facts_of(&wrong), facts_of(&[FakeTraceEvent::heap_sizes(1, [u64::MAX, 0, 0, 0, 0])]));

    // Assert
    assert!(counted.is_empty() && measured.is_empty(), "{counted:?}, {measured:?}");
}

proptest! {
    /// Covers MEMPROF-124: whatever an event has in it, the reader says that it is unreadable or tells only sizes that can be true.
    #[test]
    fn read_when_the_fields_are_anything_should_not_fail_in_another_way(kind in 12_u32..15, payload in vec(any::<u8>(), 0..160)) {
        for (_, fact) in facts_of(&[FakeTraceEvent { kind, ticks: 1, payload }]) {
            if let HeapFact::Measured(sizes) | HeapFact::Counted(sizes) = fact {
                prop_assert!(sizes.is_plausible());
            }
        }
    }
}
