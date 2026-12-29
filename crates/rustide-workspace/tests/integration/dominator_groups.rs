//! Integration tests for the dominators and the similar objects of a [`rustide_workspace::KeptHeap`].

use rustide_heap_snapshot::{AnalysisProgress, DominatorBranch, ObjectNumber, TypeNumber, TypeTotal};
use rustide_process_diagnostics::fixtures::FakeHeapStep;
use rustide_workspace::{HeapSet, KeptHeap, WantedSet};

use crate::memory_session::{heap_of, session_with, take};

/// Returns the small heap, in which the list holds the delegate and the array alone.
fn small_heap() -> KeptHeap {
    let (_computer, profiler, mut session) = session_with(&FakeHeapStep::small_heap());
    let id = take(&profiler, &mut session);
    heap_of(&session, id)
}

/// Returns the types and the sums of `branches`.
fn facts(branches: &[DominatorBranch]) -> Vec<(u32, u64, u64)> {
    branches.iter().map(|branch| (branch.kind().get(), branch.total().object_count, branch.total().bytes)).collect()
}

/// Covers MEMPROF-070 and MEMPROF-073.
#[test]
fn dominator_groups_when_a_list_holds_all_should_have_the_rest_below_it() {
    // Arrange
    let (heap, progress) = (small_heap(), AnalysisProgress::default());

    // Act
    let groups = heap.dominator_groups(&HeapSet::all(), &progress).expect("all is known");

    // Assert
    let outermost = groups.outermost(&progress).expect("nobody cancels");
    let below = groups.below(outermost.first().expect("the list is there"), &progress).expect("nobody cancels");
    assert_eq!((facts(&outermost), facts(&below)), (vec![(0, 3, 200_056)], vec![(2, 1, 200_000), (1, 1, 24)]));
    assert_eq!((groups.total(), groups.held_together()), (TypeTotal { object_count: 3, bytes: 200_056 }, TypeTotal::default()));
}

/// Covers MEMPROF-074: only what leads to the set, and only the set counts.
#[test]
fn dominator_groups_when_a_type_is_the_set_should_count_only_its_objects() {
    // Arrange
    let (heap, progress) = (small_heap(), AnalysisProgress::default());

    // Act
    let groups = heap.dominator_groups(&HeapSet::of_type(TypeNumber::new(1)), &progress).expect("all is known");

    // Assert
    let outermost = groups.outermost(&progress).expect("nobody cancels");
    let below = groups.below(outermost.first().expect("the list leads to it"), &progress).expect("nobody cancels");
    assert_eq!((facts(&outermost), facts(&below)), (vec![(0, 1, 24)], vec![(1, 1, 24)]));
}

/// Covers MEMPROF-070: the objects of a row open as a set.
#[test]
fn choose_when_a_branch_is_wanted_should_give_its_objects() {
    // Arrange
    let (heap, progress) = (small_heap(), AnalysisProgress::default());
    let groups = heap.dominator_groups(&HeapSet::all(), &progress).expect("all is known");
    let list = groups.outermost(&progress).expect("nobody cancels").swap_remove(0);

    // Act
    let chosen = heap.choose(&WantedSet::InBranch(groups, list.into()), &progress).expect("all is known");

    // Assert
    assert_eq!((chosen.total, chosen.only), (TypeTotal { object_count: 1, bytes: 32 }, heap.object_at(0x2000)));
}

/// Covers MEMPROF-075 and MEMPROF-076.
#[test]
fn similar_retention_when_asked_should_group_objects_and_show_their_paths() {
    // Arrange
    let (heap, progress) = (small_heap(), AnalysisProgress::default());

    // Act
    let similar = heap.similar_retention(&HeapSet::all(), &progress).expect("all is known");

    // Assert
    let largest = similar.groups().first().expect("there are groups");
    assert_eq!((largest.kind.get(), largest.total), (2, TypeTotal { object_count: 1, bytes: 200_000 }));
    let paths = similar.example_paths(0, &progress).expect("nobody cancels");
    let addresses: Vec<Vec<Option<u64>>> = paths.iter().map(|path| path.iter().map(|object: &ObjectNumber| heap.address_of(*object)).collect()).collect();
    assert_eq!(addresses, [[Some(0x3000), Some(0x2000)]]);
    let chosen = heap.choose(&WantedSet::HeldAlike(similar, 0), &progress).expect("all is known");
    assert_eq!(chosen.only, heap.object_at(0x3000));
}
