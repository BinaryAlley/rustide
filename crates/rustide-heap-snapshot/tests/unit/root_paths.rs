//! Unit tests for [`RootPaths`].

use proptest::prelude::*;
use rustide_testkit::Override;

use crate::{
    AnalysisProgress, HeapSnapshotError, ObjectNumber, RootDistances, RootPaths,
    fixtures::{HeapGraphFixture, HeapGraphOverrides, small_heap_graphs},
};

/// Returns the numbers of `objects`.
fn numbers(objects: Vec<ObjectNumber>) -> Vec<u32> {
    objects.into_iter().map(ObjectNumber::get).collect()
}

/// Covers MEMPROF-083: the nearest root comes first, and what is behind it is counted where the paths join.
#[test]
fn find_when_two_roots_lead_to_an_object_should_give_the_shortest_path_from_each() {
    // Arrange
    let mut graph_fixture = HeapGraphFixture::default();
    let graph = graph_fixture.create_with(HeapGraphOverrides {
        references: Override::Fixed(vec![vec![1], vec![2], vec![3], vec![], vec![2], vec![3]]),
        roots: Override::Fixed(vec![0, 4]),
        ..HeapGraphOverrides::default()
    });
    let heap = graph.analyzed();

    // Act
    let paths = RootPaths::find(ObjectNumber::new(3), &heap.holders.as_groups(), &heap.roots, &AnalysisProgress::default()).expect("nobody cancels");

    // Assert
    let found: Vec<Vec<u32>> = (0..paths.path_count()).filter_map(|place| paths.path(place)).map(numbers).collect();
    assert_eq!((found, paths.path(2)), (vec![vec![3, 2, 4], vec![3, 2, 1, 0]], None));
    assert_eq!([3, 2, 1, 4, 5].map(|object| paths.root_count(ObjectNumber::new(object))), [2, 2, 1, 1, 0]);
    // The object 5 refers to it too, but no root leads there.
    let branches = |object| numbers(paths.branches(ObjectNumber::new(object), &heap.holders.as_groups()).collect());
    assert_eq!((branches(3), branches(2), branches(0)), (vec![2], vec![1, 4], vec![]));
}

/// Covers MEMPROF-130.
#[test]
fn find_when_canceled_or_without_the_object_should_find_nothing() {
    // Arrange
    let heap = HeapGraphFixture::default().create().analyzed();
    let progress = AnalysisProgress::default();
    let missing = RootPaths::find(ObjectNumber::new(4_000), &heap.holders.as_groups(), &heap.roots, &progress).expect("nobody cancels");
    progress.cancel();

    // Act
    let result = RootPaths::find(ObjectNumber::new(0), &heap.holders.as_groups(), &heap.roots, &progress);

    // Assert
    assert_eq!((result, missing.path_count()), (Err(HeapSnapshotError::Canceled), 0));
}

proptest! {
    /// Covers MEMPROF-083: every path is one of references, ends with an object that a root holds, and the first is as short as any can be.
    #[test]
    fn find_when_the_graph_is_any_should_give_real_paths(graph in small_heap_graphs()) {
        // Arrange
        let heap = graph.analyzed();
        let count = u32::try_from(graph.references.len()).unwrap_or(0);
        let distances = RootDistances::new(&heap.distances, heap.distances.len(), &AnalysisProgress::default()).expect("they fit");

        for object in (0..count).map(ObjectNumber::new) {
            // Act
            let paths = RootPaths::find(object, &heap.holders.as_groups(), &heap.roots, &AnalysisProgress::default()).expect("nobody cancels");

            // Assert
            for place in 0..paths.path_count() {
                let path = paths.path(place).expect("the path is there");
                prop_assert_eq!(path.first(), Some(&object));
                prop_assert!(path.last().is_some_and(|last| heap.roots.holds(*last)));
                for pair in path.windows(2) {
                    prop_assert!(heap.references.as_groups().members_of(pair[1].get()).contains(&pair[0].get()));
                }
            }
            let shortest = paths.path(0).map(|path| u32::try_from(path.len() - 1).unwrap_or(0));
            prop_assert_eq!(shortest, distances.distance_of(object));
            let reached = (0..count).filter(|other| heap.roots.holds(ObjectNumber::new(*other)) && paths.root_count(ObjectNumber::new(*other)) > 0).count();
            prop_assert_eq!(reached, paths.path_count());
        }
    }
}
