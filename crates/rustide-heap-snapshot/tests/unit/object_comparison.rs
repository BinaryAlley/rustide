//! Unit tests for [`ObjectComparison`].

use std::sync::Arc;

use crate::{
    AnalysisProgress, CollectionOutcome, ComparedObjects, FollowedMemory, HeapGeneration, HeapObjectsBuffer, HeapSnapshotError, HeapStretch, HeapStretches,
    MemoryTrail, MovedStretch, ObjectAddresses, ObjectChange, ObjectComparison, ObjectSizesBuffer, TypeComparison, TypeTotal,
};

/// The heap of every snapshot of these tests: its start and its length.
const HEAP: (u64, u64) = (0x1000, 0x1000);

/// Returns the objects with these addresses, types and sizes, of two types.
fn objects(told: &[(u64, u32, u64)]) -> HeapObjectsBuffer {
    let progress = AnalysisProgress::default();
    let addresses = Arc::new(ObjectAddresses::new(told.iter().map(|(address, _, _)| *address).collect::<Vec<_>>()));
    let types: Vec<u32> = told.iter().map(|(_, number, _)| *number).collect();
    let sizes: Vec<u64> = told.iter().map(|(_, _, size)| *size).collect();
    let sizes = ObjectSizesBuffer::new(&sizes, &progress).expect("the sizes are allowed");
    HeapObjectsBuffer::new(addresses, types, sizes, 2, &progress).expect("the arrays fit together")
}

/// Returns the trail through a collection of the whole heap that has left `survivors`, each with its old start, new start and length.
fn trail(survivors: &[(u64, u64, u64)]) -> Arc<MemoryTrail> {
    let progress = AnalysisProgress::default();
    let stretch = HeapStretch { start: HEAP.0, length: HEAP.1, generation: HeapGeneration::Generation2 };
    let survivors = survivors.iter().map(|(from, to, length)| MovedStretch { from: *from, to: *to, length: *length }).collect();
    let outcome = CollectionOutcome::new(&[HEAP], survivors, &progress).expect("the stretches fit together");
    let mut memory = FollowedMemory::new(&HeapStretches::new(vec![stretch]), FollowedMemory::MAXIMUM_PIECES).expect("there is memory");
    memory.follow(&outcome, &progress).expect("it can be followed");
    Arc::new(memory.into_trail(&progress).expect("there is memory"))
}

/// Compares `before` with `after`, whose types have the same numbers, along `trails`.
#[expect(clippy::unwrap_in_result, reason = "What fails here is no part of what the tests look at, and a test cannot go on without it.")]
fn compare(before: &HeapObjectsBuffer, after: &HeapObjectsBuffer, trails: &[Arc<MemoryTrail>]) -> Result<ObjectComparison, HeapSnapshotError> {
    let progress = AnalysisProgress::default();
    let totals = [before, after].map(|objects| TypeTotal::of_all(&objects.as_objects(), &progress).expect("nobody cancels"));
    let rows = TypeComparison::compare((&[0, 1], &totals[0]), (&[0, 1], &totals[1]), &progress).expect("the lists are complete");
    // The rows are in the order of the types here, so that a test can name them.
    let rows: Vec<_> = (0..2).filter_map(|number| rows.iter().find(|row| row.type_before.is_some_and(|kind| kind.get() == number)).copied()).collect();
    ObjectComparison::find(&rows, &before.as_objects(), &after.as_objects(), trails, &progress)
}

/// Returns a total.
const fn total(object_count: u64, bytes: u64) -> TypeTotal {
    TypeTotal { object_count, bytes }
}

/// Covers MEMPROF-043: each object of the older snapshot survives or is dead, and each other one of the newer snapshot is new.
#[test]
fn find_when_objects_have_come_moved_and_gone_should_count_each_once() {
    // Arrange
    let before = objects(&[(0x10, 1, 40), (0x1000, 0, 32), (0x1020, 0, 32), (0x1800, 1, 48)]);
    let after = objects(&[(0x10, 1, 40), (0x1000, 0, 32), (0x1100, 1, 48), (0x1200, 0, 24)]);
    let trails = [trail(&[(0x1020, 0x1400, 32), (0x1800, 0x1500, 48)]), trail(&[(0x1400, 0x1000, 32), (0x1500, 0x1100, 48)])];

    // Act
    let compared = compare(&before, &after, &trails).expect("everything is known");

    // Assert
    let first = ComparedObjects { surviving: total(1, 32), new: total(1, 24), dead: total(1, 32) };
    let second = ComparedObjects { surviving: total(2, 88), new: total(0, 0), dead: total(0, 0) };
    assert_eq!((compared.row(0), compared.row(1), compared.row(2)), (Some(&first), Some(&second), None));
    assert_eq!(
        [ObjectChange::Surviving, ObjectChange::New, ObjectChange::Dead].map(|change| compared.total().of(change)),
        [total(3, 120), total(1, 24), total(1, 32)]
    );
    assert_eq!(compared.surviving_before().numbers().collect::<Vec<_>>(), [0, 2, 3]);
    assert_eq!(compared.surviving_after().numbers().collect::<Vec<_>>(), [0, 1, 2]);
}

/// Covers MEMPROF-043: what is in no part of the heap that is collected stays, and goes only when the program unloads it.
#[test]
fn find_when_an_object_outside_of_the_heap_is_gone_should_count_it_as_dead() {
    // Act
    let compared = compare(&objects(&[(0x10, 0, 40)]), &objects(&[(0x1000, 0, 40)]), &[trail(&[])]).expect("everything is known");

    // Assert
    assert_eq!(compared.total(), &ComparedObjects { surviving: total(0, 0), new: total(1, 40), dead: total(1, 40) });
}

/// Covers MEMPROF-044: a survivor that is not found again means that something about the collections is not known, so there are no numbers.
#[test]
fn find_when_a_survivor_is_not_there_should_return_contradiction() {
    let before = objects(&[(0x1000, 0, 32), (0x1020, 0, 32)]);
    let moved = || trail(&[(0x1000, 0x1100, 32)]);
    let cases = [
        ("nothing is there", objects(&[(0x1120, 0, 32)]), vec![moved()]),
        ("another type is there", objects(&[(0x1100, 1, 32)]), vec![moved()]),
        ("another size is there", objects(&[(0x1100, 0, 40)]), vec![moved()]),
        ("the heap of the next snapshot is elsewhere", objects(&[(0x9000, 0, 32)]), vec![trail(&[(0x1000, 0x9000, 32)]), trail(&[])]),
        ("nobody has followed it", objects(&[(0x1000, 0, 32)]), Vec::new()),
    ];

    for (case, after, trails) in cases {
        // Act
        let result = compare(&before, &after, &trails);

        // Assert
        assert!(matches!(result, Err(HeapSnapshotError::Contradiction { .. })), "case: {case}, {result:?}");
    }
}
