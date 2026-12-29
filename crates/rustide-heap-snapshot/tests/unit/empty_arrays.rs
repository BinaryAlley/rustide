//! Unit tests for [`EmptyArrays`].

use crate::{
    AddressWidth, AnalysisProgress, EmptyArrays, FieldKind, FieldLayout, HeapObjectsBuffer, HeapSnapshotError, ObjectAddresses, ObjectContents, ObjectNumber,
    ObjectSet, ObjectShape, ObjectSizesBuffer, TypeLayout,
};

/// Returns the bytes of an array with `count` numbers of 32 bits, of which the first `used` are 1.
fn numbers(count: u32, used: u32) -> Vec<u8> {
    let elements = (0..count).flat_map(|place| i32::from(place < used).to_le_bytes());
    count.to_le_bytes().into_iter().chain([0; 4]).chain(elements).collect()
}

/// Finds the nearly empty arrays among arrays of numbers with the bytes `arrays`. With `is_array` false the objects are no arrays.
#[expect(clippy::unwrap_in_result, reason = "What fails here is no part of what the tests look at, and a test cannot go on without it.")]
fn find(arrays: &[Vec<u8>], is_array: bool, progress: &AnalysisProgress) -> Result<EmptyArrays, HeapSnapshotError> {
    let quiet = AnalysisProgress::default();
    let lengths: Vec<u64> = arrays.iter().map(|bytes| u64::try_from(bytes.len()).unwrap_or(0) + 16).collect();
    let addresses: Vec<u64> = lengths
        .iter()
        .scan(0x1000, |next, length| {
            let address = *next;
            *next += length;
            Some(address)
        })
        .collect();
    let sizes = ObjectSizesBuffer::new(&lengths, &quiet).expect("the sizes are small");
    let objects = HeapObjectsBuffer::new(ObjectAddresses::new(addresses).into(), vec![0_u32; arrays.len()], sizes, 1, &quiet).expect("the arrays fit together");
    let element = FieldLayout { place: 0, kind: FieldKind::Signed32, name: String::new() };
    let shape = if is_array { ObjectShape::Array } else { ObjectShape::Plain };
    let layout = TypeLayout { shape, first: 8, element_length: 4, fields: vec![element] };
    let contents = ObjectContents::new(&objects.as_objects(), arrays.concat().into(), vec![layout], AddressWidth::Eight, &quiet).expect("the bytes fit");
    EmptyArrays::find(&objects.as_objects(), &contents, &ObjectSet::every(arrays.len()), progress)
}

/// Covers MEMPROF-067: three quarters of the elements have to be zero, and only those are wasted. The numbers that are 1 have zeros in them, which do not
/// count.
#[test]
fn find_when_arrays_are_nearly_empty_should_return_the_one_that_wastes_the_most_first() {
    // Arrange
    let arrays = [numbers(1_000, 250), numbers(1_000, 251), numbers(1_000, 1_000), numbers(2_000, 0)];

    // Act
    let found = find(&arrays, true, &AnalysisProgress::default()).expect("nobody cancels");

    // Assert
    let listed: Vec<(ObjectNumber, u64)> = found.arrays().iter().map(|array| (array.object, array.wasted_bytes)).collect();
    assert_eq!(listed, [(ObjectNumber::new(3), 8_000), (ObjectNumber::new(0), 3_000)]);
    assert_eq!(found.wasted_bytes(), 11_000);
}

/// Covers MEMPROF-067: arrays below 1 KB and objects that are no arrays are left alone.
#[test]
fn find_when_an_array_is_small_or_no_array_should_find_nothing() {
    // Act
    let found = [find(&[numbers(249, 0)], true, &AnalysisProgress::default()), find(&[numbers(1_000, 0)], false, &AnalysisProgress::default())];

    // Assert
    assert!(found.iter().all(|one| one.as_ref().is_ok_and(|arrays| arrays.arrays().is_empty())), "{found:?}");
}

/// Covers MEMPROF-130.
#[test]
fn find_when_canceled_should_say_so() {
    // Arrange
    let progress = AnalysisProgress::default();
    progress.cancel();

    // Act and assert
    assert_eq!(find(&[numbers(1_000, 0)], true, &progress).err(), Some(HeapSnapshotError::Canceled));
}
