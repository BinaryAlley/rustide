//! Unit tests for [`DominatorBranches`].

use std::sync::Arc;

use proptest::prelude::*;
use rustide_testkit::Override;

use crate::{
    AnalysisProgress, BranchWeights, DominatorBranch, DominatorBranches, HeapObjectsBuffer, HeapSnapshotError, ObjectAddresses, ObjectNumber, ObjectSet,
    SnapshotPart, TypeTotal,
    fixtures::{HeapGraph, HeapGraphFixture, HeapGraphOverrides, small_heap_graphs},
};

/// Returns the objects of `graph` as arrays.
fn objects_of(graph: &HeapGraph) -> HeapObjectsBuffer {
    let progress = AnalysisProgress::default();
    HeapObjectsBuffer::new(Arc::new(ObjectAddresses::new(graph.addresses())), graph.types.clone(), graph.size_arrays(), graph.type_count, &progress)
        .expect("the arrays fit together")
}

/// Returns a heap in which a root holds two lists of type 0 with three texts of type 1 below them, one text that both share, and a buffer of type 2.
fn two_lists() -> HeapGraph {
    HeapGraphFixture::default().create_with(HeapGraphOverrides {
        sizes: Override::Fixed(vec![10, 20, 1, 2, 4, 8, 100]),
        types: Override::Fixed(vec![0, 0, 1, 1, 1, 1, 2]),
        type_count: Override::Fixed(3),
        references: Override::Fixed(vec![vec![2, 3, 5], vec![4, 5], vec![], vec![], vec![], vec![], vec![]]),
        roots: Override::Fixed(vec![0, 1, 6]),
    })
}

/// Returns the types, the numbers of members, and the sums of `branches`.
fn facts(branches: &[DominatorBranch]) -> Vec<(u32, usize, u64, u64)> {
    branches.iter().map(|branch| (branch.kind().get(), branch.member_count(), branch.total().object_count, branch.total().bytes)).collect()
}

/// Covers MEMPROF-070.
#[test]
fn outermost_when_objects_have_the_same_type_should_put_them_together() {
    // Arrange
    let (graph, weights, progress) = (two_lists(), BranchWeights::default(), AnalysisProgress::default());
    let (heap, objects) = (graph.analyzed(), objects_of(&graph));
    let branches = DominatorBranches::new(heap.tree.as_tree(), objects.as_objects(), &weights).expect("they are of one heap");

    // Act
    let outermost = branches.outermost(&progress).expect("nobody cancels");

    // Assert
    assert_eq!(facts(&outermost), [(2, 1, 1, 100), (0, 2, 5, 37), (1, 1, 1, 8)]);
    assert_eq!(outermost.iter().map(DominatorBranch::has_branches).collect::<Vec<_>>(), [false, true, false]);
    assert_eq!(branches.total(), TypeTotal { object_count: 7, bytes: 145 });
}

/// Covers MEMPROF-070.
#[test]
fn below_when_a_branch_has_several_objects_should_group_what_all_of_them_hold() {
    // Arrange
    let (graph, weights, progress) = (two_lists(), BranchWeights::default(), AnalysisProgress::default());
    let (heap, objects) = (graph.analyzed(), objects_of(&graph));
    let branches = DominatorBranches::new(heap.tree.as_tree(), objects.as_objects(), &weights).expect("they are of one heap");
    let lists = branches.outermost(&progress).expect("nobody cancels").swap_remove(1);

    // Act
    let below = branches.below(&lists, &progress).expect("nobody cancels");

    // Assert
    assert_eq!(facts(&below), [(1, 3, 3, 7)]);
    let texts = branches.objects_of(below.first().expect("there is one")).map(ObjectNumber::get).collect::<Vec<_>>();
    assert_eq!((texts.len(), texts.contains(&5)), (3, false), "what both lists hold is below neither");
}

/// Covers MEMPROF-073.
#[test]
fn held_together_when_two_objects_share_one_should_count_only_that() {
    // Arrange
    let (graph, weights, progress) = (two_lists(), BranchWeights::default(), AnalysisProgress::default());
    let (heap, objects) = (graph.analyzed(), objects_of(&graph));
    let branches = DominatorBranches::new(heap.tree.as_tree(), objects.as_objects(), &weights).expect("they are of one heap");

    // Act
    let together = branches.held_together(&heap.roots, &progress);

    // Assert
    assert_eq!(together, Ok(TypeTotal { object_count: 1, bytes: 8 }));
}

/// Covers MEMPROF-074.
#[test]
fn outermost_when_only_a_set_counts_should_leave_out_branches_without_it() {
    // Arrange
    let (graph, progress) = (two_lists(), AnalysisProgress::default());
    let (heap, objects) = (graph.analyzed(), objects_of(&graph));
    let (tree, set) = (heap.tree.as_tree(), ObjectSet::from_range(&[2, 4]));
    let weights = BranchWeights::of_set(&tree, &objects.as_objects(), &set, &progress).expect("nobody cancels");
    let branches = DominatorBranches::new(tree, objects.as_objects(), &weights).expect("they are of one heap");

    // Act
    let outermost = branches.outermost(&progress).expect("nobody cancels");

    // Assert
    assert_eq!(facts(&outermost), [(0, 2, 2, 5)]);
    let below = branches.below(outermost.first().expect("there is one"), &progress).expect("nobody cancels");
    assert_eq!(facts(&below), [(1, 2, 2, 5)], "the text that is not in the set is no member");
    assert_eq!(branches.total(), TypeTotal { object_count: 2, bytes: 5 });
}

#[test]
fn new_when_the_objects_are_of_another_heap_should_return_length_mismatch() {
    // Arrange
    let (graph, weights) = (two_lists(), BranchWeights::default());
    let other = HeapGraphFixture::default().create_with(HeapGraphOverrides { sizes: Override::Fixed(vec![1]), ..HeapGraphOverrides::default() });
    let (heap, objects) = (graph.analyzed(), objects_of(&other));

    // Act
    let result = DominatorBranches::new(heap.tree.as_tree(), objects.as_objects(), &weights);

    // Assert
    assert_eq!(result.err(), Some(HeapSnapshotError::LengthMismatch { part: SnapshotPart::Dominators, expected: 1, actual: 7 }));
}

#[test]
fn outermost_when_canceled_should_return_canceled() {
    // Arrange
    let (graph, weights, progress) = (two_lists(), BranchWeights::default(), AnalysisProgress::default());
    let (heap, objects) = (graph.analyzed(), objects_of(&graph));
    let branches = DominatorBranches::new(heap.tree.as_tree(), objects.as_objects(), &weights).expect("they are of one heap");
    progress.cancel();

    // Act
    let result = branches.outermost(&progress);

    // Assert
    assert_eq!(result, Err(HeapSnapshotError::Canceled));
}

proptest! {
    /// Covers MEMPROF-070 and MEMPROF-074: whatever the heap looks like, the branches at every level have each object that counts once.
    #[test]
    fn below_when_all_branches_are_opened_should_have_each_object_of_the_set_once(graph in small_heap_graphs(), every in 1_u32..4) {
        // Arrange
        let progress = AnalysisProgress::default();
        let (heap, objects) = (graph.analyzed(), objects_of(&graph));
        let tree = heap.tree.as_tree();
        let chosen: Vec<u32> = (0..14).filter(|object| object % every == 0).collect();
        let weights = BranchWeights::of_set(&tree, &objects.as_objects(), &ObjectSet::from_range(&chosen), &progress).expect("nobody cancels");
        let branches = DominatorBranches::new(tree, objects.as_objects(), &weights).expect("they are of one heap");

        // Act
        let mut waiting = branches.outermost(&progress).expect("nobody cancels");
        let mut found = Vec::new();
        while let Some(branch) = waiting.pop() {
            found.extend(branches.objects_of(&branch).map(ObjectNumber::get));
            let below = branches.below(&branch, &progress).expect("nobody cancels");
            prop_assert_eq!(branch.has_branches(), !below.is_empty());
            waiting.extend(below);
        }

        // Assert
        let held = graph.held_without(&[]);
        let is_held = |object: u32| usize::try_from(object).ok().and_then(|place| held.get(place)).copied().unwrap_or(false);
        found.retain(|object| chosen.contains(object));
        found.sort_unstable();
        prop_assert_eq!(&found, &chosen.iter().copied().filter(|object| is_held(*object)).collect::<Vec<_>>());
        prop_assert_eq!(branches.total().object_count, u64::try_from(found.len()).unwrap_or(0));
    }
}
