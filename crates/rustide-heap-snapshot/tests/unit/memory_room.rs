//! Unit tests for taking memory that can be refused.

use crate::{
    AnalysisProgress, HeapSnapshotError, NumberGroupsBuffer,
    memory_room::{collected, filled, push_into, room_for},
    object_bits::ObjectBits,
};

/// Covers MEMPROF-125: more than any computer has is an error, whether the number of bytes can be written or not, and not the end of the process.
#[test]
fn room_for_when_there_is_not_so_much_memory_should_return_an_error() {
    // Arrange
    let most = usize::MAX / 2;

    // Act
    let refused = [room_for::<u8>(most).err(), filled(0_u8, most).err(), collected([0_u8].into_iter(), most).err(), room_for::<u64>(usize::MAX).err()];

    // Assert
    let bytes = u64::try_from(most).unwrap_or(u64::MAX);
    let expected = Some(HeapSnapshotError::OutOfMemory { bytes });
    assert_eq!(refused, [expected.clone(), expected.clone(), expected, Some(HeapSnapshotError::OutOfMemory { bytes: u64::MAX })]);
}

#[test]
fn room_for_when_there_is_enough_memory_should_have_room_for_all() {
    // Act
    let (room, zeros, some) = (room_for::<u32>(5), filled(7_u32, 3), collected(1_u32..3, 4));

    // Assert
    assert!(room.is_ok_and(|values| values.is_empty() && values.capacity() >= 5));
    assert_eq!((zeros, some), (Ok(vec![7, 7, 7]), Ok(vec![1, 2])));
}

#[test]
fn push_into_when_there_is_no_room_should_take_more_and_keep_the_order() {
    // Arrange
    let mut values = Vec::new();

    // Act
    let results: Vec<_> = (0..1_000_u32).map(|value| push_into(&mut values, value)).collect();

    // Assert
    assert!(results.iter().all(Result::is_ok));
    assert!(values.iter().copied().eq(0..1_000));
}

/// Covers MEMPROF-125: the steps that take memory by a number of objects or types say that it was refused.
#[test]
fn by_key_and_reversed_when_the_memory_is_refused_should_return_the_error() {
    // Arrange
    let progress = AnalysisProgress::default();
    let too_many = usize::MAX / 8;
    let empty = NumberGroupsBuffer { starts: vec![0].into(), members: Vec::new().into() };

    // Act
    let refused =
        [NumberGroupsBuffer::by_key(&[], too_many, &progress).err(), empty.as_groups().reversed(too_many, &progress).err(), ObjectBits::new(usize::MAX).err()];

    // Assert
    for error in refused {
        assert!(matches!(error, Some(HeapSnapshotError::OutOfMemory { .. })), "{error:?}");
    }
}
