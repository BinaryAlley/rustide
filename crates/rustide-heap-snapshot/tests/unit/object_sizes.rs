//! Unit tests for [`ObjectSizes`].

use crate::{AnalysisProgress, HeapSnapshotError, ObjectNumber, ObjectSizes, ObjectSizesBuffer, SnapshotPart};

/// The mark of a size that is in the list of large ones.
const LARGE: u32 = u32::MAX;

/// A size that needs more than 32 bits.
const LARGE_SIZE: u64 = 1 << 32;

/// What a case of arrays that do not fit is about, the sizes, the objects with large ones, these sizes, and the error.
type WrongSizes = (&'static str, &'static [u32], &'static [u32], &'static [u64], HeapSnapshotError);

#[test]
fn size_of_when_sizes_are_small_and_large_should_return_each() {
    // Arrange
    let sizes = [24, u64::from(u32::MAX) - 1, u64::from(u32::MAX), 1 << 40, 0];
    let buffer = ObjectSizesBuffer::new(&sizes, &AnalysisProgress::default()).expect("the sizes are allowed");

    // Act
    let read: Vec<u64> = (0..5).map(|object| buffer.as_sizes().size_of(ObjectNumber::new(object))).collect();

    // Assert
    assert_eq!(read, sizes);
    assert_eq!(buffer.large_objects, [2, 3]);
}

#[test]
fn size_of_when_object_is_not_there_should_return_nothing() {
    // Arrange
    let buffer = ObjectSizesBuffer::new(&[24], &AnalysisProgress::default()).expect("the sizes are allowed");

    // Act
    let size = buffer.as_sizes().size_of(ObjectNumber::new(1));

    // Assert
    assert_eq!(size, 0);
}

#[test]
fn new_when_all_sizes_together_are_too_large_should_return_too_many() {
    // Act
    let result = ObjectSizesBuffer::new(&[u64::MAX, 1], &AnalysisProgress::default());

    // Assert
    assert!(matches!(result, Err(HeapSnapshotError::TooMany { part: SnapshotPart::Bytes, .. })), "unexpected result: {result:?}");
}

#[test]
fn new_when_the_list_of_large_sizes_does_not_fit_should_say_what_is_wrong() {
    // Arrange
    let part = SnapshotPart::LargeSizes;
    let cases: [WrongSizes; 6] = [
        ("lists of different lengths", &[LARGE], &[0], &[], HeapSnapshotError::LengthMismatch { part, expected: 1, actual: 0 }),
        ("mark without a size", &[LARGE, 5], &[], &[], HeapSnapshotError::LengthMismatch { part, expected: 1, actual: 0 }),
        ("size without a mark", &[LARGE, 5], &[1], &[LARGE_SIZE], HeapSnapshotError::Contradiction { part, place: 0 }),
        ("object that is not there", &[LARGE, 5], &[2], &[LARGE_SIZE], HeapSnapshotError::OutOfRange { part, place: 0, number: 2, count: 2 }),
        ("the same object twice", &[LARGE, LARGE], &[0, 0], &[LARGE_SIZE, LARGE_SIZE], HeapSnapshotError::NotRising { part, place: 1 }),
        ("all together too large", &[LARGE, 1], &[0], &[u64::MAX], HeapSnapshotError::TooMany { part: SnapshotPart::Bytes, limit: 1 << 62, count: u64::MAX }),
    ];

    for (case, sizes, large_objects, large_sizes, expected) in cases {
        // Act
        let result = ObjectSizes::new(sizes, large_objects, large_sizes, &AnalysisProgress::default());

        // Assert
        assert_eq!(result.err(), Some(expected), "case: {case}");
    }
}
