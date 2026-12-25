//! Unit tests for [`TypeTotal`].

use crate::{AnalysisProgress, HeapObjects, HeapSnapshotError, ObjectSet, ObjectSizesBuffer, TypeTotal};

#[test]
fn of_all_when_called_should_count_the_objects_and_bytes_of_each_type() {
    // Arrange
    let progress = AnalysisProgress::default();
    let sizes = ObjectSizesBuffer::new(&[10, 1 << 33, 30], &progress).expect("the sizes are allowed");
    let objects = HeapObjects::new(&[1, 2, 3], &[2, 0, 2], sizes.as_sizes(), 3, &progress).expect("the arrays fit together");

    // Act
    let totals = TypeTotal::of_all(&objects, &progress).expect("nobody cancels");

    // Assert
    let expected = [(1, 1 << 33), (0, 0), (2, 40)].map(|(object_count, bytes)| TypeTotal { object_count, bytes });
    assert_eq!(totals, expected);
    assert_eq!(TypeTotal::sum(&totals), TypeTotal { object_count: 3, bytes: (1 << 33) + 40 });
}

#[test]
fn of_set_when_called_should_count_only_the_objects_of_the_set() {
    // Arrange
    let progress = AnalysisProgress::default();
    let sizes = ObjectSizesBuffer::new(&[10, 20, 30], &progress).expect("the sizes are allowed");
    let objects = HeapObjects::new(&[1, 2, 3], &[1, 0, 1], sizes.as_sizes(), 2, &progress).expect("the arrays fit together");

    // Act
    let totals = TypeTotal::of_set(&objects, &ObjectSet::from_range(&[2]), &progress);

    // Assert
    assert_eq!(totals, Ok(vec![TypeTotal::default(), TypeTotal { object_count: 1, bytes: 30 }]));
}

#[test]
fn of_all_when_canceled_should_return_canceled() {
    // Arrange
    let progress = AnalysisProgress::default();
    let sizes = ObjectSizesBuffer::new(&[10], &progress).expect("the sizes are allowed");
    let objects = HeapObjects::new(&[1], &[0], sizes.as_sizes(), 1, &progress).expect("the arrays fit together");
    progress.cancel();

    // Act
    let result = TypeTotal::of_all(&objects, &progress);

    // Assert
    assert_eq!(result, Err(HeapSnapshotError::Canceled));
}
