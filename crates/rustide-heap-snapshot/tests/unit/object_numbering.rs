//! Unit tests for [`ObjectNumbering`].

use proptest::prelude::*;

use crate::{
    AnalysisProgress, ArrivedReferences, HeapSnapshotError, NumberGroupsBuffer, ObjectNumber, ObjectNumbering, SnapshotPart,
    fixtures::{HeapGraph, small_heap_graphs},
};

#[test]
fn new_when_objects_arrive_in_any_order_should_number_them_by_address() {
    // Arrange
    let progress = AnalysisProgress::default();

    // Act
    let numbering = ObjectNumbering::new(&[300, 100, 200], &progress).expect("each address is there once");

    // Assert
    assert_eq!(numbering.addresses(), [100, 200, 300]);
    assert_eq!(numbering.in_order(&['c', 'a', 'b'], &progress), Ok(vec!['a', 'b', 'c']));
    let found = [100, 300, 99, 101, u64::MAX].map(|address| numbering.object_at(address));
    assert_eq!(found, [Some(0), Some(2), None, None, None].map(|number| number.map(ObjectNumber::new)));
}

#[test]
fn new_when_an_address_arrives_twice_should_return_not_rising() {
    // Act
    let result = ObjectNumbering::new(&[300, 100, 300], &AnalysisProgress::default());

    // Assert
    assert_eq!(result.err(), Some(HeapSnapshotError::NotRising { part: SnapshotPart::Addresses, place: 2 }));
}

#[test]
fn in_order_when_there_are_other_objects_should_return_length_mismatch() {
    // Arrange
    let numbering = ObjectNumbering::new(&[1, 2], &AnalysisProgress::default()).expect("each address is there once");

    // Act
    let result = numbering.in_order(&[7], &AnalysisProgress::default());

    // Assert
    assert_eq!(result, Err(HeapSnapshotError::LengthMismatch { part: SnapshotPart::Addresses, expected: 2, actual: 1 }));
}

#[test]
fn references_when_an_address_is_no_object_should_leave_it_out_and_count_it() {
    // Arrange
    let progress = AnalysisProgress::default();
    let numbering = ObjectNumbering::new(&[20, 10], &progress).expect("each address is there once");
    let arrived = ArrivedReferences { counts: &[2, 1], targets: &[10, 15, 20], pairs: &[(10, 10), (10, 99), (98, 10)] };

    // Act
    let resolved = numbering.references(&arrived, &progress).expect("the counts fit to the targets");

    // Assert
    assert_eq!(resolved.references, NumberGroupsBuffer { starts: vec![0, 2, 3].into(), members: vec![1, 0, 0].into() });
    assert_eq!(resolved.unknown_address_count, 3);
}

#[test]
fn references_when_counts_do_not_fit_should_return_length_mismatch() {
    // Arrange
    let progress = AnalysisProgress::default();
    let numbering = ObjectNumbering::new(&[10, 20], &progress).expect("each address is there once");
    let part = SnapshotPart::References;
    let cases: [(&str, &[u32], &[u64], HeapSnapshotError); 3] = [
        ("an object without a count", &[1], &[10], HeapSnapshotError::LengthMismatch { part, expected: 2, actual: 1 }),
        ("a lost reference", &[1, 1], &[10], HeapSnapshotError::LengthMismatch { part, expected: 2, actual: 1 }),
        ("counts beyond any number", &[u32::MAX, u32::MAX], &[], HeapSnapshotError::LengthMismatch { part, expected: 8_589_934_590, actual: 0 }),
    ];

    for (case, counts, targets, expected) in cases {
        // Act
        let result = numbering.references(&ArrivedReferences { counts, targets, pairs: &[] }, &progress);

        // Assert
        assert_eq!(result.err(), Some(expected), "case: {case}");
    }
}

/// Returns a strategy for a graph and an order in which its objects arrive.
fn graph_with_arrivals() -> impl Strategy<Value = (HeapGraph, Vec<usize>)> {
    small_heap_graphs().prop_flat_map(|graph| {
        let arrivals: Vec<usize> = (0..graph.sizes.len()).collect();
        (Just(graph), Just(arrivals).prop_shuffle())
    })
}

proptest! {
    #[test]
    fn references_when_objects_arrive_in_any_order_should_be_those_of_the_graph((graph, arrivals) in graph_with_arrivals()) {
        // Arrange
        let progress = AnalysisProgress::default();
        let addresses = graph.addresses();
        let arrived_addresses: Vec<u64> = arrivals.iter().map(|object| addresses[*object]).collect();
        let targets_of = |object: usize| graph.references[object].iter().map(|target| addresses[*target as usize]);
        let targets: Vec<u64> = arrivals.iter().flat_map(|object| targets_of(*object)).collect();
        let counts: Vec<u32> = arrivals.iter().map(|object| u32::try_from(graph.references[*object].len()).expect("the graph is small")).collect();
        let numbering = ObjectNumbering::new(&arrived_addresses, &progress).expect("each address is there once");

        // Act
        let resolved = numbering.references(&ArrivedReferences { counts: &counts, targets: &targets, pairs: &[] }, &progress);

        // Assert
        prop_assert_eq!(resolved.map(|resolved| (resolved.references, resolved.unknown_address_count)), Ok((graph.reference_arrays(), 0)));
    }
}
