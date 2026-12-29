//! Unit tests for [`NumberGroups`].

use proptest::prelude::*;

use crate::{AnalysisProgress, HeapSnapshotError, NumberGroups, NumberGroupsBuffer, SnapshotPart, fixtures::small_heap_graphs};

#[test]
fn new_when_arrays_fit_together_should_give_the_members_of_each_group() {
    // Act
    let groups = NumberGroups::new(&[0, 2, 2, 3], &[1, 0, 2], 3, &AnalysisProgress::default()).expect("the arrays fit together");

    // Assert
    assert_eq!(groups.group_count(), 3);
    assert_eq!([groups.members_of(0), groups.members_of(1), groups.members_of(2), groups.members_of(3)], [&[1, 0][..], &[], &[2], &[]]);
}

#[test]
fn new_when_there_are_no_groups_should_be_empty() {
    // Act
    let groups = NumberGroups::new(&[0], &[], 0, &AnalysisProgress::default()).expect("one start is that of no groups");

    // Assert
    assert_eq!((groups.group_count(), groups.members_of(0).len()), (0, 0));
}

#[test]
fn new_when_arrays_do_not_fit_together_should_say_what_is_wrong() {
    // Arrange
    let part = SnapshotPart::References;
    let cases: [(&str, &[u32], &[u32], HeapSnapshotError); 5] = [
        ("no start at all", &[], &[], HeapSnapshotError::LengthMismatch { part, expected: 1, actual: 0 }),
        ("first start is not zero", &[1, 1], &[0], HeapSnapshotError::NotRising { part, place: 0 }),
        ("starts fall", &[0, 2, 1, 2], &[0, 0], HeapSnapshotError::NotRising { part, place: 2 }),
        ("last start is not the end", &[0, 1], &[0, 0], HeapSnapshotError::LengthMismatch { part, expected: 1, actual: 2 }),
        ("member that is not there", &[0, 2], &[0, 5], HeapSnapshotError::OutOfRange { part, place: 1, number: 5, count: 1 }),
    ];

    for (case, starts, members, expected) in cases {
        // Act
        let result = NumberGroups::new(starts, members, 1, &AnalysisProgress::default());

        // Assert
        assert_eq!(result.err(), Some(expected), "case: {case}");
    }
}

#[test]
fn reversed_when_called_should_tell_in_which_groups_each_member_is() {
    // Arrange
    let buffer = NumberGroupsBuffer { starts: vec![0, 3, 4, 5].into(), members: vec![2, 1, 2, 2, 0].into() };

    // Act
    let reversed = buffer.as_groups().reversed(3, &AnalysisProgress::default());

    // Assert
    assert_eq!(reversed, Ok(NumberGroupsBuffer { starts: vec![0, 1, 2, 5].into(), members: vec![2, 0, 0, 0, 1].into() }));
}

#[test]
fn reversed_when_canceled_should_return_canceled() {
    // Arrange
    let buffer = NumberGroupsBuffer { starts: vec![0, 1].into(), members: vec![0].into() };
    let progress = AnalysisProgress::default();
    progress.cancel();

    // Act
    let result = buffer.as_groups().reversed(1, &progress);

    // Assert
    assert_eq!(result, Err(HeapSnapshotError::Canceled));
}

#[test]
fn by_key_when_called_should_put_equal_keys_together_in_their_order() {
    // Act
    let groups = NumberGroupsBuffer::by_key(&[1, 0, 1, 3], 4, &AnalysisProgress::default());

    // Assert
    assert_eq!(groups, Ok(NumberGroupsBuffer { starts: vec![0, 1, 3, 3, 4].into(), members: vec![1, 0, 2, 3].into() }));
}

#[test]
fn by_key_when_a_key_is_not_there_should_return_out_of_range() {
    // Act
    let result = NumberGroupsBuffer::by_key(&[0, 4], 4, &AnalysisProgress::default());

    // Assert
    assert_eq!(result, Err(HeapSnapshotError::OutOfRange { part: SnapshotPart::Types, place: 1, number: 4, count: 4 }));
}

proptest! {
    #[test]
    fn reversed_when_done_twice_should_give_the_same_groups_with_members_in_order(graph in small_heap_graphs()) {
        // Arrange
        let progress = AnalysisProgress::default();
        let count = graph.references.len();
        let holders = graph.reference_arrays().as_groups().reversed(count, &progress).expect("nobody cancels");
        let mut expected = graph;
        expected.references.iter_mut().for_each(|targets| targets.sort_unstable());

        // Act
        let references = holders.as_groups().reversed(count, &progress);

        // Assert
        prop_assert_eq!(references, Ok(expected.reference_arrays()));
    }
}
