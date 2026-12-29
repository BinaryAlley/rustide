//! Unit tests for [`DominatorTree`].

use proptest::prelude::*;
use rustide_testkit::Override;

use crate::{
    AnalysisProgress, DirectDominator, DominatorTree, DominatorTreeBuffer, HeapObjects, HeapRoot, HeapRoots, HeapSnapshotError, NumberGroups, ObjectNumber,
    ObjectSet, RootKind, SnapshotPart, TypeTotal,
    fixtures::{HeapGraph, HeapGraphFixture, HeapGraphOverrides, small_heap_graphs},
};

/// What stands in the arrays for an object that nothing holds.
const UNHELD: u32 = u32::MAX;

/// What a case of a wrong tree is about, its dominators, order and ends, and the error.
type WrongTree = (&'static str, &'static [u32], &'static [u32], &'static [u32], HeapSnapshotError);

#[test]
fn work_out_when_two_objects_hold_a_third_should_put_it_below_what_holds_both() {
    // Arrange
    let mut graph_fixture = HeapGraphFixture::default();
    let graph = graph_fixture.create_with(HeapGraphOverrides {
        sizes: Override::Fixed(vec![1, 10, 100, 1_000, 10_000]),
        references: Override::Fixed(vec![vec![1, 2], vec![3], vec![3], vec![], vec![0]]),
        roots: Override::Fixed(vec![0]),
        ..HeapGraphOverrides::default()
    });

    // Act
    let buffer = graph.analyzed().tree;

    // Assert
    let tree = buffer.as_tree();
    let dominators: Vec<DirectDominator> = (0..5).map(|object| tree.direct_dominator(ObjectNumber::new(object))).collect();
    let top = DirectDominator::Object(ObjectNumber::new(0));
    assert_eq!(dominators, [DirectDominator::Roots, top, top, top, DirectDominator::Unheld]);
    let retained: Vec<u64> = (0..5).map(|object| tree.retained_size(ObjectNumber::new(object))).collect();
    assert_eq!(retained, [1_111, 10, 100, 1_000, 0]);
    assert_eq!((tree.held_count(), tree.retained_objects(ObjectNumber::new(4)).len()), (4, 0));
}

#[test]
fn work_out_when_there_are_no_objects_should_be_empty() {
    // Arrange
    let mut graph_fixture = HeapGraphFixture::default();
    let graph = graph_fixture.create_with(HeapGraphOverrides { references: Override::Fixed(vec![]), ..HeapGraphOverrides::default() });

    // Act
    let buffer = graph.analyzed().tree;

    // Assert
    assert_eq!(buffer, DominatorTreeBuffer { dominators: vec![], order: vec![], ends: vec![], retained_sizes: vec![] });
}

#[test]
fn work_out_when_a_chain_is_a_million_long_should_retain_all_that_is_behind_each_object() {
    // Arrange
    let mut graph_fixture = HeapGraphFixture::default();
    let count = 1_000_000_u32;
    // Each object also refers back to the one before it and to the first, as in a list with links in both directions.
    let targets = |object: u32| if object + 1 < count { vec![object + 1, object.saturating_sub(1), 0] } else { vec![0] };
    let graph = graph_fixture.create_with(HeapGraphOverrides {
        sizes: Override::Fixed(vec![1; 1_000_000]),
        references: Override::Fixed((0..count).map(targets).collect()),
        roots: Override::Fixed(vec![0]),
        ..HeapGraphOverrides::default()
    });

    // Act
    let buffer = graph.analyzed().tree;

    // Assert
    assert!((0..count).all(|object| buffer.as_tree().retained_size(ObjectNumber::new(object)) == u64::from(count - object)));
}

#[test]
fn work_out_when_arrays_belong_to_different_snapshots_should_return_length_mismatch() {
    // Arrange
    let mut graph_fixture = HeapGraphFixture::default();
    let graph = graph_fixture.create();
    let (references, sizes) = (graph.reference_arrays(), graph.size_arrays());
    let holders = NumberGroups::new(&[0], &[], 0, &AnalysisProgress::default()).expect("one start is that of no groups");

    // Act
    let result = DominatorTreeBuffer::work_out(&references.as_groups(), &holders, &graph.heap_roots(), &sizes.as_sizes(), &AnalysisProgress::default());

    // Assert
    assert_eq!(result, Err(HeapSnapshotError::LengthMismatch { part: SnapshotPart::References, expected: graph.sizes.len(), actual: 0 }));
}

#[test]
fn work_out_when_canceled_should_return_canceled() {
    // Arrange
    let mut graph_fixture = HeapGraphFixture::default();
    let graph = graph_fixture.create();
    let (references, sizes) = (graph.reference_arrays(), graph.size_arrays());
    let holders = references.as_groups().reversed(graph.sizes.len(), &AnalysisProgress::default()).expect("nobody has canceled yet");
    let progress = AnalysisProgress::default();
    progress.cancel();

    // Act
    let result = DominatorTreeBuffer::work_out(&references.as_groups(), &holders.as_groups(), &graph.heap_roots(), &sizes.as_sizes(), &progress);

    // Assert
    assert_eq!(result, Err(HeapSnapshotError::Canceled));
}

#[test]
fn required_memory_when_there_are_more_objects_should_be_larger() {
    // Act
    let memory = DominatorTreeBuffer::required_memory(2_000);

    // Assert
    assert!(memory > DominatorTreeBuffer::required_memory(1_000));
    assert!(memory >= 2_000 * 20, "the result alone is larger than {memory}");
}

#[test]
fn new_when_arrays_are_no_tree_should_say_where() {
    // Arrange
    let part = SnapshotPart::Dominators;
    let wrong = |place| HeapSnapshotError::Contradiction { part, place };
    let cases: [WrongTree; 9] = [
        ("a circle", &[1, 0], &[0, 1], &[2, 2], wrong(0)),
        ("its own dominator", &[0, 2], &[0, 1], &[1, 2], wrong(0)),
        ("another dominator than the order says", &[2, 2], &[0, 1], &[2, 2], wrong(1)),
        ("an object twice", &[2, 0], &[0, 0], &[2, 2], wrong(1)),
        ("an end before its start", &[2, 2], &[0, 1], &[0, 2], wrong(0)),
        ("an end behind that of its dominator", &[2, 0], &[0, 1], &[2, 3], wrong(1)),
        ("a dominated object that the order lacks", &[2, 0], &[0], &[1], wrong(1)),
        ("an object that is not there", &[2, 2], &[0, 9], &[1, 2], HeapSnapshotError::OutOfRange { part, place: 1, number: 9, count: 2 }),
        ("ends for other objects", &[2, UNHELD], &[0], &[1, 2], HeapSnapshotError::LengthMismatch { part, expected: 1, actual: 2 }),
    ];

    for (case, dominators, order, ends, expected) in cases {
        // Act
        let result = DominatorTree::new(dominators, order, ends, &[1, 1], &AnalysisProgress::default());

        // Assert
        assert_eq!(result.err(), Some(expected), "case: {case}");
    }
}

#[test]
fn new_when_retained_sizes_are_of_another_snapshot_should_return_length_mismatch() {
    // Act
    let result = DominatorTree::new(&[1], &[0], &[1], &[], &AnalysisProgress::default());

    // Assert
    assert_eq!(result.err(), Some(HeapSnapshotError::LengthMismatch { part: SnapshotPart::RetainedSizes, expected: 1, actual: 0 }));
}

/// Returns the sum of the sizes of the objects that are marked in `marks`.
fn marked_size(graph: &HeapGraph, marks: impl Iterator<Item = bool>) -> u64 {
    graph.sizes.iter().zip(marks).filter(|(_, is_marked)| *is_marked).map(|(size, _)| size).sum()
}

proptest! {
    #[test]
    fn work_out_when_graph_is_small_should_agree_with_removing_each_object(graph in small_heap_graphs()) {
        // Arrange
        let held = graph.held_without(&[]);

        // Act
        let buffer = graph.analyzed().tree;

        // Assert
        let tree = buffer.as_tree();
        for (object, is_held) in (0_u32..).zip(&held) {
            let number = ObjectNumber::new(object);
            let rest = graph.held_without(&[object]);
            let retained: Vec<u32> = (0_u32..).zip(held.iter().zip(&rest)).filter(|(_, (before, after))| **before && !**after).map(|(other, _)| other).collect();
            let mut found = tree.retained_objects(number).to_vec();
            found.sort_unstable();
            prop_assert_eq!(found, retained, "object {}", object);
            prop_assert_eq!(tree.retained_size(number), marked_size(&graph, held.iter().zip(&rest).map(|(before, after)| *before && !*after)));
            let dominators = graph.dominators_of(object);
            let nearest = dominators.iter().copied().max_by_key(|dominator| graph.dominators_of(*dominator).len());
            let expected = match nearest {
                _ if !is_held => DirectDominator::Unheld,
                None => DirectDominator::Roots,
                Some(dominator) => DirectDominator::Object(ObjectNumber::new(dominator)),
            };
            prop_assert_eq!(tree.direct_dominator(number), expected, "object {}", object);
        }
    }

    #[test]
    fn new_when_given_a_worked_out_tree_should_take_it(graph in small_heap_graphs()) {
        // Arrange
        let tree = graph.analyzed().tree;

        // Act
        let result = DominatorTree::new(&tree.dominators, &tree.order, &tree.ends, &tree.retained_sizes, &AnalysisProgress::default());

        // Assert
        prop_assert!(result.is_ok(), "unexpected result: {:?}", result);
    }

    #[test]
    fn retained_by_type_when_called_should_count_each_object_once(graph in small_heap_graphs()) {
        // Arrange
        let progress = AnalysisProgress::default();
        let (addresses, sizes, buffer) = (graph.addresses(), graph.size_arrays(), graph.analyzed().tree);
        let objects = HeapObjects::new(&addresses, &graph.types, sizes.as_sizes(), graph.type_count, &progress).expect("the arrays fit together");
        let type_of = |object: &u32| graph.types[*object as usize];
        let is_first_of_its_type = |object: &u32| graph.dominators_of(*object).iter().all(|dominator| type_of(dominator) != type_of(object));

        // Act
        let retained = buffer.as_tree().retained_by_type(&objects, &progress).expect("nobody cancels");

        // Assert
        for (number, bytes) in (0_u32..).zip(retained) {
            let held: Vec<u32> = (0..14).zip(graph.held_without(&[])).filter(|(_, is_held)| *is_held).map(|(object, _)| object).collect();
            let first = held.iter().filter(|object| type_of(object) == number && is_first_of_its_type(object));
            let expected: u64 = first.map(|object| buffer.as_tree().retained_size(ObjectNumber::new(*object))).sum();
            prop_assert_eq!(bytes, expected, "type {}", number);
        }
    }

    #[test]
    fn retained_by_set_when_called_should_agree_with_removing_the_set(graph in small_heap_graphs(), chosen in 0_u32..1 << 14) {
        // Arrange
        let analyzed = graph.analyzed();
        let members: Vec<u32> = (0..14).filter(|object| chosen & (1 << object) != 0 && (*object as usize) < graph.sizes.len()).collect();
        let (before, after) = (graph.held_without(&[]), graph.held_without(&members));

        // Act
        let retained = analyzed.tree.as_tree().retained_by_set(
            &ObjectSet::from_range(&members),
            &analyzed.references.as_groups(),
            &analyzed.roots,
            &AnalysisProgress::default(),
        );

        // Assert
        let found: Vec<u32> = retained.expect("nobody cancels").objects().map(ObjectNumber::get).collect();
        let expected: Vec<u32> = (0_u32..).zip(before.iter().zip(&after)).filter(|(_, (was_held, is_held))| **was_held && !**is_held).map(|(object, _)| object).collect();
        prop_assert_eq!(found, expected);
    }
}

/// Covers MEMPROF-067: what another root holds too does not wait for its finalizer.
#[test]
fn held_only_by_when_another_root_reaches_some_should_leave_those_out() {
    // Arrange
    let mut graph_fixture = HeapGraphFixture::default();
    let graph = graph_fixture.create_with(HeapGraphOverrides {
        references: Override::Fixed(vec![vec![1, 2], vec![], vec![], vec![2], vec![0]]),
        roots: Override::Fixed(vec![0, 3]),
        ..HeapGraphOverrides::default()
    });
    let heap = graph.analyzed();
    let progress = AnalysisProgress::default();
    let root = |object, kind| HeapRoot { object: ObjectNumber::new(object), kind, number: 0 };
    let roots = HeapRoots::new(5, vec![root(0, RootKind::Finalizer), root(3, RootKind::Handle)], &progress).expect("they fit");

    // Act
    let waiting = heap.tree.as_tree().held_only_by(RootKind::Finalizer, &heap.references.as_groups(), &roots, &progress).expect("nobody cancels");
    let none = heap.tree.as_tree().held_only_by(RootKind::CountedHandle, &heap.references.as_groups(), &roots, &progress).expect("nobody cancels");

    // Assert
    assert_eq!((waiting.objects().map(ObjectNumber::get).collect::<Vec<_>>(), none.object_count()), (vec![0, 1], 0));
}

/// Covers MEMPROF-066: an object below another one counts with that one alone.
#[test]
fn outermost_by_type_when_objects_hold_others_should_count_only_the_outermost() {
    // Arrange
    let mut graph_fixture = HeapGraphFixture::default();
    let graph = graph_fixture.create_with(HeapGraphOverrides {
        sizes: Override::Fixed(vec![1, 10, 100, 1_000]),
        types: Override::Fixed(vec![0, 1, 0, 1]),
        type_count: Override::Fixed(2),
        references: Override::Fixed(vec![vec![1], vec![], vec![], vec![]]),
        roots: Override::Fixed(vec![0, 2]),
    });
    let sizes = graph.size_arrays();
    let addresses = graph.addresses();
    let objects = HeapObjects::new(&addresses, &graph.types, sizes.as_sizes(), 2, &AnalysisProgress::default()).expect("they fit");

    // Act
    let totals = graph.analyzed().tree.as_tree().outermost_by_type(&objects, &AnalysisProgress::default()).expect("nobody cancels");

    // Assert
    assert_eq!(totals, [TypeTotal { object_count: 2, bytes: 111 }, TypeTotal::default()]);
}

/// Covers MEMPROF-061: a group counts what its members retain once, also when one of another type in the group holds it.
#[test]
fn retained_by_group_when_types_are_in_one_group_should_count_each_object_once() {
    // Arrange
    let mut graph_fixture = HeapGraphFixture::default();
    let graph = graph_fixture.create_with(HeapGraphOverrides {
        sizes: Override::Fixed(vec![1, 10, 100]),
        types: Override::Fixed(vec![0, 1, 2]),
        type_count: Override::Fixed(3),
        references: Override::Fixed(vec![vec![1], vec![2], vec![]]),
        roots: Override::Fixed(vec![0]),
    });
    let sizes = graph.size_arrays();
    let addresses = graph.addresses();
    let objects = HeapObjects::new(&addresses, &graph.types, sizes.as_sizes(), 3, &AnalysisProgress::default()).expect("they fit");
    let groups_of = |object: ObjectNumber| if object.get() == 0 { vec![0] } else { vec![0, 1] };

    // Act
    let retained = graph.analyzed().tree.as_tree().retained_by_group(&objects, groups_of, 3, &AnalysisProgress::default()).expect("nobody cancels");

    // Assert
    assert_eq!(retained, [111, 110, 0]);
}
