//! Unit tests for [`RetentionGroups`].

use std::sync::Arc;

use proptest::prelude::*;
use rustide_testkit::Override;

use crate::{
    AnalysisProgress, HeapObjectsBuffer, HeapSnapshotError, ObjectAddresses, ObjectNumber, ObjectSet, RetentionGroups, RootDistances, ShortestPaths,
    SnapshotPart,
    fixtures::{HeapGraph, HeapGraphFixture, HeapGraphOverrides, small_heap_graphs},
};

/// Returns the groups of all objects of `graph`, each with its type and its objects.
fn grouped(graph: &HeapGraph) -> Vec<(u32, Vec<u32>)> {
    let groups = groups_of(graph, &AnalysisProgress::default()).expect("nobody cancels");
    let of_each = groups.groups().iter().enumerate();
    of_each.map(|(place, group)| (group.kind.get(), groups.members_of(place).to_vec())).collect()
}

/// Returns what is worked out about the groups of all objects of `graph` with `progress`.
#[expect(clippy::unwrap_in_result, reason = "What fails here is no part of what the tests look at, and a test cannot go on without it.")]
fn groups_of(graph: &HeapGraph, progress: &AnalysisProgress) -> Result<RetentionGroups, HeapSnapshotError> {
    let (heap, objects) = (graph.analyzed(), objects_of(graph));
    let distances = RootDistances::new(&heap.distances, heap.distances.len(), &AnalysisProgress::default()).expect("they are of the heap");
    let paths = ShortestPaths::new(heap.holders.as_groups(), distances);
    RetentionGroups::work_out(&ObjectSet::every(graph.sizes.len()), &objects.as_objects(), &paths, progress)
}

/// Returns the objects of `graph` as arrays.
fn objects_of(graph: &HeapGraph) -> HeapObjectsBuffer {
    let progress = AnalysisProgress::default();
    HeapObjectsBuffer::new(Arc::new(ObjectAddresses::new(graph.addresses())), graph.types.clone(), graph.size_arrays(), graph.type_count, &progress)
        .expect("the arrays fit together")
}

/// Returns the heap of a single chain that a root holds at object 0, whose objects have the types `types`.
fn chain(types: Vec<u32>) -> HeapGraph {
    let count = u32::try_from(types.len()).expect("a test has few objects");
    HeapGraphFixture::default().create_with(HeapGraphOverrides {
        type_count: Override::Fixed(usize::try_from(types.iter().max().copied().unwrap_or(0) + 1).expect("a test has few types")),
        types: Override::Fixed(types),
        references: Override::Fixed((1..=count).map(|next| if next < count { vec![next] } else { vec![] }).collect()),
        roots: Override::Fixed(vec![0]),
        ..HeapGraphOverrides::default()
    })
}

/// Covers MEMPROF-076.
#[test]
fn work_out_when_one_type_is_held_in_two_ways_should_make_two_groups() {
    // Arrange: a cache of type 0 and a page of type 1 hold texts of type 2.
    let graph = HeapGraphFixture::default().create_with(HeapGraphOverrides {
        sizes: Override::Fixed(vec![1, 1, 10, 10, 50]),
        types: Override::Fixed(vec![0, 1, 2, 2, 2]),
        type_count: Override::Fixed(3),
        references: Override::Fixed(vec![vec![2, 3], vec![4], vec![], vec![], vec![]]),
        roots: Override::Fixed(vec![0, 1]),
    });

    // Act
    let groups = grouped(&graph);

    // Assert
    assert_eq!(groups, [(2, vec![4]), (2, vec![2, 3]), (0, vec![0]), (1, vec![1])]);
}

/// Covers MEMPROF-076: a row of the same type counts once.
#[test]
fn work_out_when_a_list_links_its_entries_should_put_all_entries_together() {
    // Arrange
    let graph = chain(vec![0, 1, 1, 1, 1]);

    // Act
    let groups = grouped(&graph);

    // Assert
    assert_eq!(groups.iter().map(|(kind, members)| (*kind, members.len())).max(), Some((1, 4)));
    assert_eq!(groups.len(), 2);
}

/// Covers MEMPROF-076: only the 32 types nearest to the object count.
#[test]
fn work_out_when_paths_differ_only_far_away_should_put_the_objects_together() {
    // Arrange: two types take turns, so that no type repeats and the paths of the objects differ in their lengths alone.
    let graph = chain((0..80).map(|place| place % 2).collect());

    // Act
    let groups = grouped(&graph);

    // Assert
    let far: Vec<usize> = groups.iter().map(|(_, members)| members.len()).filter(|count| *count > 1).collect();
    assert_eq!(far.iter().sum::<usize>(), 49, "those from the 32nd on see 32 types and no root: {groups:?}");
    assert_eq!(far.len(), 2, "one for each type");
}

#[test]
fn work_out_when_nothing_holds_an_object_should_keep_it_apart() {
    // Arrange
    let graph = HeapGraphFixture::default().create_with(HeapGraphOverrides {
        types: Override::Fixed(vec![0, 0]),
        type_count: Override::Fixed(1),
        references: Override::Fixed(vec![vec![], vec![]]),
        roots: Override::Fixed(vec![0]),
        ..HeapGraphOverrides::default()
    });

    // Act
    let groups = grouped(&graph);

    // Assert
    assert_eq!(groups.len(), 2);
}

#[test]
fn work_out_when_canceled_should_return_canceled() {
    // Arrange
    let (graph, progress) = (chain(vec![0, 1]), AnalysisProgress::default());
    progress.cancel();

    // Act
    let result = groups_of(&graph, &progress);

    // Assert
    assert_eq!(result, Err(HeapSnapshotError::Canceled));
}

#[test]
fn work_out_when_the_objects_are_of_another_heap_should_return_length_mismatch() {
    // Arrange
    let (heap, objects) = (chain(vec![0, 1]).analyzed(), objects_of(&chain(vec![0])));
    let progress = AnalysisProgress::default();
    let distances = RootDistances::new(&heap.distances, 2, &progress).expect("they are of the heap");
    let paths = ShortestPaths::new(heap.holders.as_groups(), distances);

    // Act
    let result = RetentionGroups::work_out(&ObjectSet::every(1), &objects.as_objects(), &paths, &progress);

    // Assert
    assert_eq!(result, Err(HeapSnapshotError::LengthMismatch { part: SnapshotPart::References, expected: 1, actual: 2 }));
}

/// Covers MEMPROF-075.
#[test]
fn most_different_when_paths_meet_at_different_places_should_return_those_that_meet_last() {
    // Arrange: 5 and 6 are below 3, 7 is below 4, and both are below 1; 8 is below 2, which another root holds.
    let references = vec![vec![1], vec![3, 4], vec![8], vec![5, 6], vec![7], vec![], vec![], vec![], vec![]];
    let graph = HeapGraphFixture::default().create_with(HeapGraphOverrides {
        references: Override::Fixed(references),
        roots: Override::Fixed(vec![0, 2]),
        ..HeapGraphOverrides::default()
    });
    let (heap, progress) = (graph.analyzed(), AnalysisProgress::default());
    let distances = RootDistances::new(&heap.distances, graph.sizes.len(), &progress).expect("they are of the heap");
    let paths = ShortestPaths::new(heap.holders.as_groups(), distances);
    let cases: [(&[u32], &[u32]); 5] = [(&[5, 6, 7], &[5, 7]), (&[5, 6, 7, 8], &[5, 8]), (&[5, 6], &[5, 6]), (&[5], &[5]), (&[], &[])];

    for (members, expected) in cases {
        // Act
        let found = paths.most_different(members, &progress).expect("nobody cancels");

        // Assert
        assert_eq!(found.into_iter().map(ObjectNumber::get).collect::<Vec<_>>(), expected, "{members:?}");
    }
}

proptest! {
    /// Covers MEMPROF-076: the groups are those that comparing the types along all paths one by one makes.
    #[test]
    fn work_out_when_the_heap_is_any_should_group_by_the_types_on_the_paths(graph in small_heap_graphs()) {
        // Arrange
        let heap = graph.analyzed();
        let distances = RootDistances::new(&heap.distances, graph.sizes.len(), &AnalysisProgress::default()).expect("they are of the heap");
        let paths = ShortestPaths::new(heap.holders.as_groups(), distances);
        let types_of = |object: u32| {
            let number = ObjectNumber::new(object);
            let mut types: Vec<u32> = paths.path_of(number).filter_map(|passed| graph.types.get(usize::try_from(passed.get()).ok()?).copied()).collect();
            types.dedup();
            (distances.distance_of(number).is_some(), types)
        };

        // Act
        let groups = grouped(&graph);

        // Assert
        prop_assert_eq!(groups.iter().map(|(_, members)| members.len()).sum::<usize>(), graph.sizes.len());
        let kept: Vec<_> = groups.iter().map(|(_, members)| members.iter().map(|object| types_of(*object)).collect::<Vec<_>>()).collect();
        prop_assert!(kept.iter().all(|group| group.windows(2).all(|pair| pair.first() == pair.last())));
        let mut firsts: Vec<_> = kept.iter().filter_map(|group| group.first()).collect();
        firsts.sort();
        firsts.dedup();
        prop_assert_eq!(firsts.len(), groups.len(), "no two groups are the same");
    }
}
