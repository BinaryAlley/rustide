//! Unit tests for [`TypeComparison`].

use crate::{AnalysisProgress, HeapSnapshotError, SnapshotPart, TypeComparison, TypeNumber, TypeTotal};

/// Returns the totals with these numbers of objects and bytes.
fn totals(numbers: &[(u64, u64)]) -> Vec<TypeTotal> {
    numbers.iter().map(|(object_count, bytes)| TypeTotal { object_count: *object_count, bytes: *bytes }).collect()
}

#[test]
fn compare_when_types_have_changed_should_put_the_largest_growth_on_top() {
    // Arrange
    let before = (["Order", "Cache", "Gone", "Empty"], totals(&[(1, 100), (5, 50), (2, 80), (0, 0)]));
    let after = (["Empty", "New", "Cache", "Order"], totals(&[(0, 0), (1, 10), (6, 90), (1, 100)]));

    // Act
    let rows = TypeComparison::compare((&before.0, &before.1), (&after.0, &after.1), &AnalysisProgress::default()).expect("the lists are complete");

    // Assert
    let told: Vec<_> = rows.iter().map(|row| (row.type_before.map(TypeNumber::get), row.type_after.map(TypeNumber::get), row.byte_difference())).collect();
    assert_eq!(told, [(Some(1), Some(2), 40), (None, Some(1), 10), (Some(0), Some(3), 0), (Some(2), None, -80)]);
    let objects: Vec<_> = rows.iter().map(TypeComparison::object_difference).collect();
    assert_eq!(objects, [1, 1, 0, -2]);
    assert_eq!(rows.last().map(|row| (row.before, row.after)), Some((TypeTotal { object_count: 2, bytes: 80 }, TypeTotal::default())));
}

#[test]
fn compare_when_a_name_occurs_twice_should_pair_the_types_in_their_order() {
    // Arrange
    let before = (["Same", "Same"], totals(&[(1, 10), (1, 20)]));
    let after = (["Same", "Same", "Same"], totals(&[(1, 13), (1, 22), (1, 1)]));

    // Act
    let rows = TypeComparison::compare((&before.0, &before.1), (&after.0, &after.1), &AnalysisProgress::default()).expect("the lists are complete");

    // Assert
    let told: Vec<_> = rows.iter().map(|row| (row.type_before.map(TypeNumber::get), row.type_after.map(TypeNumber::get), row.byte_difference())).collect();
    assert_eq!(told, [(Some(0), Some(0), 3), (Some(1), Some(1), 2), (None, Some(2), 1)]);
}

#[test]
fn compare_when_a_type_has_no_key_should_return_length_mismatch() {
    // Act
    let result = TypeComparison::compare((&["One"], &totals(&[(1, 1), (1, 1)])), (&[], &[]), &AnalysisProgress::default());

    // Assert
    assert_eq!(result, Err(HeapSnapshotError::LengthMismatch { part: SnapshotPart::Types, expected: 2, actual: 1 }));
}

#[test]
fn compare_when_canceled_should_return_canceled() {
    // Arrange
    let progress = AnalysisProgress::default();
    progress.cancel();

    // Act
    let result = TypeComparison::compare((&["One"], &totals(&[(1, 1)])), (&["One"], &totals(&[(1, 1)])), &progress);

    // Assert
    assert_eq!(result, Err(HeapSnapshotError::Canceled));
}
