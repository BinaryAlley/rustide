//! Unit tests for [`TraceObjectReader`]. Those of [`TraceReader`](crate::trace_reader::TraceReader) cover what is no stream.

use crate::{
    fixtures::FakeTrace,
    trace_clock::TraceClock,
    trace_end::TraceEnd,
    trace_object::TraceObject,
    trace_object_reader::{BLOCK_TOO_LARGE, MAXIMUM_BLOCK_SIZE, TraceObjectReader},
};

/// Reads all objects of `stream`, of which at most `piece` bytes arrive at a time, and returns them with why there are no more.
fn read_all(stream: &[u8], piece: usize) -> (Vec<TraceObject>, TraceEnd) {
    let mut rest = stream;
    let mut reader = TraceObjectReader::new(move |buffer: &mut [u8]| {
        let count = rest.len().min(piece).min(buffer.len());
        let (now, later) = rest.split_at(count);
        buffer[..count].copy_from_slice(now);
        rest = later;
        if count == 0 { Err(TraceEnd::Closed) } else { Ok(count) }
    });
    let mut objects = Vec::new();
    loop {
        match reader.next_object() {
            Ok(object) => objects.push(object),
            Err(end) => return (objects, end),
        }
    }
}

#[test]
fn next_object_when_the_stream_arrives_in_pieces_should_return_the_same_objects() {
    // Arrange
    let large = vec![7; 200_000];
    let stream = FakeTrace::with_address_length(5, 1_000, 4)
        .with_object("MetadataBlock", &[1])
        .with_object("EventBlock", &large)
        .with_object("StackBlock", &[2, 3])
        .with_object("SPBlock", &[4, 5, 6])
        .with_object("EventBlock", &[])
        .ended()
        .into_bytes();
    let expected = [
        TraceObject::Beginning { clock: TraceClock::new(5, 1_000).expect("the clock goes forward"), address_length: 4 },
        TraceObject::Descriptions(vec![1]),
        TraceObject::Events(large),
        TraceObject::Stacks(vec![2, 3]),
        TraceObject::SequencePoint(vec![4, 5, 6]),
        TraceObject::Events(Vec::new()),
    ];

    for piece in [1, 3, 4_093, usize::MAX] {
        // Act
        let (objects, end) = read_all(&stream, piece);

        // Assert
        assert!(objects == expected, "pieces of {piece} bytes gave {} objects", objects.len());
        assert_eq!(end, TraceEnd::Finished, "pieces of {piece} bytes");
    }
}

/// Covers MEMPROF-124: only the size of a block ends the stream as too large, so that this can be told from other nonsense.
#[test]
fn next_object_when_something_is_too_large_should_say_whether_it_is_a_block() {
    // Arrange
    let maximum = i32::try_from(MAXIMUM_BLOCK_SIZE).expect("the size fits");
    let ends = |name: &str, size| read_all(&FakeTrace::new(0, 1).with_object_of_size(name, size, &[]).into_bytes(), usize::MAX).1;

    // Act
    let found = [ends("EventBlock", maximum), ends("EventBlock", maximum + 1), ends("EventBlock", -1), ends(&"x".repeat(100), 0)];

    // Assert
    assert!(matches!(found, [TraceEnd::Closed, BLOCK_TOO_LARGE, BLOCK_TOO_LARGE, TraceEnd::Unreadable(_)]), "{found:?}");
    assert_ne!(found[3], BLOCK_TOO_LARGE);
}
