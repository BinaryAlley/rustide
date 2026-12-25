//! Unit tests for [`EventNumbers`].

use crate::{
    HeapSnapshotGap,
    event_numbers::{EventNumbers, MAXIMUM_WRITERS},
    heap_end::HeapEnd,
    trace_end::TraceEnd,
};

/// Returns the content of a sequence point with these threads and numbers.
fn point(last_numbers: &[(u64, u32)]) -> Vec<u8> {
    let count = u32::try_from(last_numbers.len()).expect("a test has few threads");
    let entries = last_numbers.iter().flat_map(|(writer_id, number)| [&writer_id.to_le_bytes()[..], &number.to_le_bytes()].concat());
    [0; 8].into_iter().chain(count.to_le_bytes()).chain(entries).collect()
}

/// Returns what has taken in the events `numbers` of the thread 1.
fn numbers_after(numbers: &[u32]) -> EventNumbers {
    let mut taken = EventNumbers::default();
    for number in numbers {
        taken.take(1, *number).expect("no event is missing");
    }
    taken
}

/// Covers MEMPROF-036: the numbers have four bytes and go on with 0 after the highest one, which no program reaches in a test.
#[test]
fn take_when_the_numbers_begin_again_at_zero_should_go_on() {
    // Arrange
    let mut numbers = numbers_after(&[1]);
    numbers.writers.get_mut(&1).expect("the thread is known").last = u32::MAX - 1;

    // Act
    let results = [u32::MAX, 0, 1, 2].map(|number| numbers.take(1, number));

    // Assert
    assert_eq!(results, [Ok(()), Ok(()), Ok(()), Ok(())]);
    assert_eq!(numbers.take_point(&point(&[(1, u32::MAX)])), Ok(()));
    assert_eq!(numbers.take(1, 4), Err(HeapEnd::incomplete(HeapSnapshotGap::EventNumbers)));
}

/// Covers MEMPROF-124: what is kept of each thread takes a limited amount of memory.
#[test]
fn take_when_there_are_too_many_threads_should_refuse_them() {
    // Arrange
    let mut numbers = EventNumbers::default();
    let last = u64::try_from(MAXIMUM_WRITERS).expect("the count fits");
    for writer_id in 1..=last {
        numbers.take(writer_id, 1).expect("so many threads are allowed");
    }

    // Act
    let results = [numbers.take(last + 1, 1), numbers.take(last, 2)];

    // Assert
    assert!(matches!(results, [Err(HeapEnd::Stream(TraceEnd::Unreadable(_))), Ok(())]), "{results:?}");
}

/// Covers MEMPROF-036: a sequence point can still speak of a thread that has ended and whose number another one has got.
#[test]
fn take_point_when_a_thread_has_begun_anew_should_know_both() {
    // Arrange
    let numbers = numbers_after(&[1, 2, 3, 4, 5, 1, 2, 1]);
    let cases = [
        ("the first thread", vec![(1, 5)], true),
        ("all of them", vec![(1, 5), (1, 2), (1, 1)], true),
        ("a later event of the first thread", vec![(1, 6)], false),
        ("a thread without events", vec![(2, 0)], true),
        ("no thread", vec![], true),
    ];

    for (case, last_numbers, is_complete) in cases {
        // Act
        let result = numbers.take_point(&point(&last_numbers));

        // Assert
        assert_eq!(result.is_ok(), is_complete, "case: {case}, {result:?}");
    }
}

/// Covers MEMPROF-116.
#[test]
fn take_point_when_it_has_less_than_it_says_should_be_unreadable() {
    // Arrange
    let whole = point(&[(1, 1), (1, 1)]);
    let numbers = numbers_after(&[1]);

    for length in 0..whole.len() {
        // Act
        let result = numbers.take_point(&whole[..length]);

        // Assert
        assert!(matches!(result, Err(HeapEnd::Stream(TraceEnd::Unreadable(_)))), "{length} bytes: {result:?}");
    }
}
