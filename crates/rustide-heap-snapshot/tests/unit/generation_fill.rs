//! Unit tests for [`GenerationFill`].

use std::sync::Arc;

use crate::{
    AnalysisProgress, GenerationFill, HeapGeneration, HeapObjectsBuffer, HeapSnapshotError, HeapStretch, HeapStretches, ObjectAddresses, ObjectNumber,
    ObjectSet, ObjectSizesBuffer, TypeTotal,
};

/// Returns objects of one type at the places and with the sizes in `told`.
fn objects(told: &[(u64, u64)]) -> HeapObjectsBuffer {
    let progress = AnalysisProgress::default();
    let addresses: Vec<u64> = told.iter().map(|(address, _)| *address).collect();
    let sizes: Vec<u64> = told.iter().map(|(_, size)| *size).collect();
    let numbering = crate::ObjectNumbering::new(&addresses, &progress).expect("the addresses rise");
    let shared: Arc<ObjectAddresses> = numbering.shared_addresses();
    let kept = ObjectSizesBuffer::new(&sizes, &progress).expect("the sizes are small");
    HeapObjectsBuffer::new(shared, vec![0; told.len()], kept, 1, &progress).expect("the arrays fit together")
}

/// Covers MEMPROF-068 and MEMPROF-077: each byte of a stretch is used, pinned or free, and the pieces of free memory are counted.
#[test]
fn work_out_when_a_stretch_has_gaps_should_tell_what_is_used_pinned_and_free() {
    // Arrange
    let heap = objects(&[(0x1000, 100), (0x1100, 200), (0x9000, 24)]);
    let stretches = HeapStretches::new(vec![HeapStretch { start: 0x1000, length: 0x400, generation: HeapGeneration::Generation1 }]);
    let pinned = ObjectSet::from_range(&[1]);

    // Act
    let fills = GenerationFill::work_out(&heap.as_objects(), &stretches, &pinned, &AnalysisProgress::default()).expect("nobody cancels");

    // Assert
    let [first, other] = fills.as_slice() else { panic!("two parts have something: {fills:?}") };
    assert_eq!((first.generation, first.stretch_count, first.total_bytes), (HeapGeneration::Generation1, 1, 0x400));
    assert_eq!((first.used, first.pinned), (TypeTotal { object_count: 2, bytes: 300 }, TypeTotal { object_count: 1, bytes: 200 }));
    // The first piece is between the two objects, the other behind the second up to the end.
    assert_eq!((first.free_bytes(), first.free_piece_count, first.largest_free_piece), (724, 2, 0x400 - 0x100 - 200));
    let sums = first.slices.iter().fold((0, 0, 0), |sum, slice| (sum.0 + slice.used, sum.1 + slice.pinned, sum.2 + slice.free));
    assert_eq!(sums, (100, 200, 724));
    // The pinned object is drawn at its place, which is a quarter of the way.
    let place = first.slices.iter().position(|slice| slice.pinned > 0);
    assert_eq!(place, Some(first.slices.len() / 4));
    assert_eq!((other.generation, other.used.object_count, other.total_bytes, other.slices.len()), (HeapGeneration::Other, 1, 0, 0));
}

/// Covers MEMPROF-124: an object that says that it is larger than its stretch fills no more than that.
#[test]
fn work_out_when_an_object_is_too_large_should_stay_inside_the_stretch() {
    // Arrange
    let heap = objects(&[(0x1000, 1 << 40)]);
    let stretches = HeapStretches::new(vec![HeapStretch { start: 0x1000, length: 3, generation: HeapGeneration::Large }]);

    // Act
    let fills = GenerationFill::work_out(&heap.as_objects(), &stretches, &ObjectSet::default(), &AnalysisProgress::default()).expect("nobody cancels");

    // Assert
    let slices: Vec<(u64, u64)> = fills.iter().flat_map(|fill| &fill.slices).map(|slice| (slice.used, slice.free)).collect();
    assert_eq!((slices, fills.first().map(GenerationFill::free_bytes)), (vec![(1, 0); 3], Some(0)));
}

/// Covers MEMPROF-130.
#[test]
fn work_out_when_canceled_should_end() {
    // Arrange
    let progress = AnalysisProgress::default();
    progress.cancel();

    // Act
    let result = GenerationFill::work_out(&objects(&[(1, 1)]).as_objects(), &HeapStretches::default(), &ObjectSet::from_range(&[]), &progress);

    // Assert
    assert_eq!(result, Err(HeapSnapshotError::Canceled));
    assert_eq!(ObjectSet::default().objects().next(), None::<ObjectNumber>);
}
