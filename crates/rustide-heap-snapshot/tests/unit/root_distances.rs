//! Unit tests for [`RootDistances`].

use proptest::prelude::*;

use crate::{AnalysisProgress, HeapSnapshotError, ObjectNumber, RootDistances, SnapshotPart, fixtures::small_heap_graphs};

#[test]
fn new_when_a_distance_is_longer_than_any_path_should_return_out_of_range() {
    // Act
    let result = RootDistances::new(&[0, 2], 2, &AnalysisProgress::default());

    // Assert
    assert_eq!(result.err(), Some(HeapSnapshotError::OutOfRange { part: SnapshotPart::RootDistances, place: 1, number: 2, count: 2 }));
}

#[test]
fn new_when_there_are_other_objects_should_return_length_mismatch() {
    // Act
    let result = RootDistances::new(&[0, 1], 3, &AnalysisProgress::default());

    // Assert
    assert_eq!(result.err(), Some(HeapSnapshotError::LengthMismatch { part: SnapshotPart::RootDistances, expected: 3, actual: 2 }));
}

proptest! {
    #[test]
    fn work_out_when_graph_is_small_should_agree_with_the_simple_way(graph in small_heap_graphs()) {
        // Arrange
        let progress = AnalysisProgress::default();
        let references = graph.reference_arrays();

        // Act
        let distances = RootDistances::work_out(&references.as_groups(), &graph.heap_roots(), &progress).expect("nobody cancels");

        // Assert
        let count = graph.sizes.len();
        let view = RootDistances::new(&distances, count, &progress).expect("the distances were worked out");
        let found: Vec<Option<u32>> = (0_u32..).take(count).map(|object| view.distance_of(ObjectNumber::new(object))).collect();
        prop_assert_eq!(found, graph.distances_without(&[]));
    }
}
