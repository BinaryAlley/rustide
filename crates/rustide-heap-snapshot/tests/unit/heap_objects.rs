//! Unit tests for [`HeapObjects`].

use std::sync::Arc;

use crate::{
    AnalysisProgress, HeapObjects, HeapObjectsBuffer, HeapSnapshotError, MAXIMUM_TYPE_COUNT, ObjectAddresses, ObjectNumber, ObjectNumbering, ObjectSizesBuffer,
    SnapshotPart, TypeNumber,
};

/// What a case of arrays that do not fit is about, the addresses, the types, how many of these there are, and the error.
type WrongObjects = (&'static str, &'static [u64], &'static [u32], usize, HeapSnapshotError);

#[test]
fn new_when_arrays_fit_together_should_tell_everything_about_an_object() {
    // Arrange
    let sizes = ObjectSizesBuffer::new(&[24, 32], &AnalysisProgress::default()).expect("the sizes are allowed");

    // Act
    let objects = HeapObjects::new(&[0x10, 0x40], &[1, 0], sizes.as_sizes(), 2, &AnalysisProgress::default()).expect("the arrays fit together");

    // Assert
    let second = ObjectNumber::new(1);
    assert_eq!((objects.object_count(), objects.type_count()), (2, 2));
    assert_eq!((objects.address_of(second), objects.type_of(second), objects.size_of(second)), (Some(0x40), Some(TypeNumber::new(0)), 32));
    assert_eq!((objects.address_of(ObjectNumber::new(2)), objects.type_of(ObjectNumber::new(2))), (None, None));
}

#[test]
fn new_when_arrays_do_not_fit_together_should_say_what_is_wrong() {
    // Arrange
    let sizes = ObjectSizesBuffer::new(&[24, 32], &AnalysisProgress::default()).expect("the sizes are allowed");
    let (addresses, types) = (SnapshotPart::Addresses, SnapshotPart::Types);
    let cases: [WrongObjects; 6] = [
        ("too few addresses", &[1], &[0, 0], 1, HeapSnapshotError::LengthMismatch { part: addresses, expected: 2, actual: 1 }),
        ("too many types", &[1, 2], &[0, 0, 0], 1, HeapSnapshotError::LengthMismatch { part: types, expected: 2, actual: 3 }),
        ("the same address twice", &[7, 7], &[0, 0], 1, HeapSnapshotError::NotRising { part: addresses, place: 1 }),
        ("addresses fall", &[7, 6], &[0, 0], 1, HeapSnapshotError::NotRising { part: addresses, place: 1 }),
        ("a type that is not there", &[1, 2], &[0, 1], 1, HeapSnapshotError::OutOfRange { part: types, place: 1, number: 1, count: 1 }),
        ("more types than allowed", &[1, 2], &[0, 0], MAXIMUM_TYPE_COUNT + 1, HeapSnapshotError::TooMany { part: types, limit: 1_000_000, count: 1_000_001 }),
    ];

    for (case, addresses_of_case, types_of_case, type_count, expected) in cases {
        // Act
        let result = HeapObjects::new(addresses_of_case, types_of_case, sizes.as_sizes(), type_count, &AnalysisProgress::default());

        // Assert
        assert_eq!(result.err(), Some(expected), "case: {case}");
    }
}

#[test]
fn object_at_when_asked_for_addresses_should_find_only_the_first_byte_of_an_object() {
    // Arrange
    let addresses: Vec<u64> = (1..=1_000).map(|number| number * 100).collect();
    let sizes = ObjectSizesBuffer::new(&[24; 1_000], &AnalysisProgress::default()).expect("the sizes are allowed");
    let objects = HeapObjects::new(&addresses, &[0; 1_000], sizes.as_sizes(), 1, &AnalysisProgress::default()).expect("the arrays fit together");
    let cases = [(0, None), (100, Some(0)), (101, None), (25_700, Some(256)), (100_000, Some(999)), (100_001, None), (u64::MAX, None)];

    for (address, expected) in cases {
        // Act
        let found = objects.object_at(address);

        // Assert
        assert_eq!(found, expected.map(ObjectNumber::new), "address: {address}");
    }
}

#[test]
fn object_around_when_address_is_inside_of_an_object_should_find_it() {
    // Arrange
    let sizes = ObjectSizesBuffer::new(&[24, 24], &AnalysisProgress::default()).expect("the sizes are allowed");
    let objects = HeapObjects::new(&[100, 200], &[0, 0], sizes.as_sizes(), 1, &AnalysisProgress::default()).expect("the arrays fit together");
    let cases = [(99, None), (100, Some(0)), (123, Some(0)), (124, None), (223, Some(1)), (224, None)];

    for (address, expected) in cases {
        // Act
        let found = objects.object_around(address);

        // Assert
        assert_eq!(found, expected.map(ObjectNumber::new), "address: {address}");
    }
}

/// Covers MEMPROF-120: whoever keeps a snapshot keeps the addresses once, also while the numbering still needs them.
#[test]
fn as_objects_when_the_arrays_are_kept_should_give_the_objects_without_a_copy_of_the_addresses() {
    // Arrange
    let progress = AnalysisProgress::default();
    let numbering = ObjectNumbering::new(&[0x40, 0x10], &progress).expect("each address is there once");
    let sizes = ObjectSizesBuffer::new(&[24, 32], &progress).expect("the sizes are allowed");
    let buffer = HeapObjectsBuffer::new(numbering.shared_addresses(), vec![1, 0], sizes, 2, &progress).expect("the arrays fit together");

    // Act
    let objects = buffer.as_objects();

    // Assert
    let second = ObjectNumber::new(1);
    assert_eq!((objects.address_of(second), objects.type_of(second), objects.size_of(second)), (Some(0x40), Some(TypeNumber::new(0)), 32));
    assert_eq!((objects.object_count(), objects.type_count(), Arc::strong_count(&numbering.shared_addresses())), (2, 2, 3));
}

#[test]
fn new_of_a_buffer_when_arrays_do_not_fit_together_should_say_what_is_wrong() {
    // Arrange
    let sizes = ObjectSizesBuffer::new(&[24, 32], &AnalysisProgress::default()).expect("the sizes are allowed");

    // Act
    let result = HeapObjectsBuffer::new(Arc::new(ObjectAddresses::new(vec![1, 2])), vec![0, 1], sizes, 1, &AnalysisProgress::default());

    // Assert
    assert_eq!(result.err(), Some(HeapSnapshotError::OutOfRange { part: SnapshotPart::Types, place: 1, number: 1, count: 1 }));
}
