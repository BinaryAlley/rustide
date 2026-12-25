//! Hostile-input tests for [`rustide_heap_snapshot`]: arrays that no runtime tells and no file of ours has.

use rustide_heap_snapshot::{
    AnalysisProgress, ArrivedReferences, DirectDominator, DominatorTree, HeapRoot, HeapRoots, HeapSnapshotError, HoldingPaths, NumberGroups, ObjectNumber,
    ObjectNumbering, ObjectSet, RootDistances, RootKind, SnapshotPart,
    fixtures::{HeapGraphFixture, HeapGraphOverrides},
};
use rustide_testkit::Override;

#[test]
fn new_when_starts_are_the_largest_numbers_should_return_length_mismatch() {
    // Act
    let result = NumberGroups::new(&[0, u32::MAX, u32::MAX], &[0], 1, &AnalysisProgress::default());

    // Assert
    assert!(matches!(result, Err(HeapSnapshotError::LengthMismatch { part: SnapshotPart::References, .. })), "unexpected result: {result:?}");
}

#[test]
fn new_when_a_tree_is_a_long_circle_should_return_an_error() {
    // Arrange
    let count = 100_000_u32;
    let dominators: Vec<u32> = (0..count).map(|object| (object + 1) % count).collect();
    let order: Vec<u32> = (0..count).collect();
    let ends = vec![count; 100_000];
    let retained_sizes = vec![u64::MAX; 100_000];

    // Act
    let result = DominatorTree::new(&dominators, &order, &ends, &retained_sizes, &AnalysisProgress::default());

    // Assert
    assert_eq!(result.err(), Some(HeapSnapshotError::Contradiction { part: SnapshotPart::Dominators, place: 0 }));
}

#[test]
fn find_when_distances_are_of_another_snapshot_should_still_end() {
    // Arrange
    let mut graph_fixture = HeapGraphFixture::default();
    let progress = AnalysisProgress::default();
    let analyzed = graph_fixture
        .create_with(HeapGraphOverrides {
            references: Override::Fixed(vec![vec![1, 2], vec![3, 0], vec![3, 1], vec![2, 0]]),
            roots: Override::Fixed(vec![0]),
            ..HeapGraphOverrides::default()
        })
        .analyzed();
    let cases: [(&str, [u32; 4]); 4] =
        [("all at a root", [0; 4]), ("none held", [u32::MAX; 4]), ("the wrong way round", [3, 2, 1, 0]), ("none at a root", [3; 4])];

    for (case, distances) in cases {
        let distances = RootDistances::new(&distances, 4, &progress).expect("each is short enough for a path");
        let tree = analyzed.tree.as_tree();

        // Act
        let paths = HoldingPaths::find(ObjectNumber::new(3), &analyzed.holders.as_groups(), &analyzed.roots, &tree, &distances, &progress);

        // Assert
        let paths = paths.expect("nobody cancels");
        assert_eq!(paths.shared.first(), Some(&ObjectNumber::new(3)), "case: {case}");
        assert!(paths.ways.len() <= 5, "case: {case}");
    }
}

#[test]
fn find_when_the_object_is_not_there_should_return_no_way() {
    // Arrange
    let mut graph_fixture = HeapGraphFixture::default();
    let analyzed = graph_fixture.create().analyzed();

    // Act
    let paths = analyzed.holding_paths(u32::MAX, &AnalysisProgress::default()).expect("nobody cancels");

    // Assert
    assert!(paths.ways.is_empty() && !paths.has_more, "unexpected ways: {paths:?}");
    assert_eq!(analyzed.tree.as_tree().direct_dominator(ObjectNumber::new(u32::MAX)), DirectDominator::Unheld);
}

#[test]
fn retained_by_set_when_a_member_is_not_there_should_leave_it_out() {
    // Arrange
    let mut graph_fixture = HeapGraphFixture::default();
    let analyzed = graph_fixture.create().analyzed();
    let members = [u32::MAX, u32::MAX];

    // Act
    let retained = analyzed.tree.as_tree().retained_by_set(
        &ObjectSet::from_range(&members),
        &analyzed.references.as_groups(),
        &analyzed.roots,
        &AnalysisProgress::default(),
    );

    // Assert
    assert_eq!(retained.map(|set| set.object_count()), Ok(0));
}

#[test]
fn new_when_a_root_has_the_largest_number_should_return_out_of_range() {
    // Arrange
    let root = HeapRoot { object: ObjectNumber::new(u32::MAX), kind: RootKind::WeakHandle, number: u32::MAX };

    // Act
    let result = HeapRoots::new(0, vec![root], &AnalysisProgress::default());

    // Assert
    assert_eq!(result.err(), Some(HeapSnapshotError::OutOfRange { part: SnapshotPart::Roots, place: 0, number: u32::MAX, count: 0 }));
}

#[test]
fn references_when_every_address_is_unknown_should_count_them_all() {
    // Arrange
    let progress = AnalysisProgress::default();
    let numbering = ObjectNumbering::new(&[u64::MAX, 0], &progress).expect("each address is there once");
    let arrived = ArrivedReferences { counts: &[1, 1], targets: &[1, u64::MAX - 1], pairs: &[(1, u64::MAX)] };

    // Act
    let resolved = numbering.references(&arrived, &progress).expect("the counts fit to the targets");

    // Assert
    assert_eq!((resolved.references.members.len(), resolved.unknown_address_count), (0, 3));
}
