//! Unit tests for [`HeldObjects`].

use proptest::prelude::*;
use rustide_testkit::Override;

use crate::{
    AnalysisProgress, HeapSnapshotError, HeldObjects, ObjectNumber, ObjectSet,
    fixtures::{HeapGraph, HeapGraphFixture, HeapGraphOverrides, small_heap_graphs},
};

/// Returns a heap with the `references` of its objects, whose object 0 a root holds.
fn heap_with(references: Vec<Vec<u32>>) -> HeapGraph {
    let sizes = Override::Fixed(vec![24; references.len()]);
    let references = Override::Fixed(references);
    HeapGraphFixture::default().create_with(HeapGraphOverrides { sizes, references, roots: Override::Fixed(vec![0]), ..HeapGraphOverrides::default() })
}

/// Finds in `graph` what only the objects `delegates` hold, each of which points to the first object that it refers to.
fn find(graph: &HeapGraph, delegates: &[u32], progress: &AnalysisProgress) -> Result<Vec<u32>, HeapSnapshotError> {
    let analyzed = graph.analyzed();
    let held = HeldObjects { tree: analyzed.tree.as_tree(), holders: analyzed.holders.as_groups(), roots: &analyzed.roots };
    let targets = graph.references.clone();
    let target_of = |object: ObjectNumber| {
        let first = || usize::try_from(object.get()).ok().and_then(|place| targets.get(place)?.first().copied());
        delegates.contains(&object.get()).then(|| first().map(ObjectNumber::new))
    };
    held.held_by_delegates(target_of, progress).map(|set: ObjectSet<'static>| set.objects().map(ObjectNumber::get).collect())
}

/// Covers MEMPROF-067: the window 2 is there only because of the handler 1, and what it holds itself refers back to it.
#[test]
fn held_by_delegates_when_only_a_handler_and_its_own_objects_point_to_an_object_should_find_it() {
    // Arrange
    let graph = heap_with(vec![vec![1], vec![2], vec![3], vec![2]]);

    // Act
    let found = find(&graph, &[1], &AnalysisProgress::default());

    // Assert
    assert_eq!(found, Ok(vec![2]));
}

/// Covers MEMPROF-067: two handlers point to one object, which is found once.
#[test]
fn held_by_delegates_when_several_handlers_point_to_an_object_should_find_it_once() {
    // Arrange
    let graph = heap_with(vec![vec![1, 2], vec![3], vec![3], vec![]]);

    // Act
    let found = find(&graph, &[1, 2], &AnalysisProgress::default());

    // Assert
    assert_eq!(found, Ok(vec![3]));
}

/// Covers MEMPROF-067: an object that something else holds as well would stay without the handler.
#[test]
fn held_by_delegates_when_something_else_holds_the_object_should_not_find_it() {
    // Arrange
    let graph = heap_with(vec![vec![1, 2], vec![2], vec![]]);
    let of_root = heap_with(vec![vec![1], vec![0]]);

    // Act
    let found = [find(&graph, &[1], &AnalysisProgress::default()), find(&of_root, &[1], &AnalysisProgress::default())];

    // Assert
    assert_eq!(found, [Ok(Vec::new()), Ok(Vec::new())]);
}

/// Covers MEMPROF-067: a handler of several handlers points to another one, which is no finding.
#[test]
fn held_by_delegates_when_a_handler_points_to_a_handler_should_find_only_the_object_behind_it() {
    // Arrange
    let graph = heap_with(vec![vec![1], vec![2], vec![3], vec![]]);

    // Act
    let found = find(&graph, &[1, 2], &AnalysisProgress::default());

    // Assert
    assert_eq!(found, Ok(vec![3]));
}

/// Covers MEMPROF-130.
#[test]
fn held_by_delegates_when_canceled_should_say_so() {
    // Arrange
    let progress = AnalysisProgress::default();
    progress.cancel();

    // Act
    let found = find(&heap_with(vec![vec![1], vec![2], vec![]]), &[1], &progress);

    // Assert
    assert_eq!(found, Err(HeapSnapshotError::Canceled));
}

proptest! {
    /// Covers MEMPROF-067: whatever refers to what, an object is found exactly when no root would hold it if no handler pointed to it.
    #[test]
    fn held_by_delegates_should_find_what_would_be_free_without_the_handlers(graph in small_heap_graphs(), chosen in any::<u32>()) {
        // Arrange
        let count = u32::try_from(graph.sizes.len()).unwrap_or(0);
        let delegates: Vec<u32> = (0..count).filter(|object| chosen >> (object % 32) & 1 == 1).collect();
        let is_held = graph.held_without(&[]);
        let targets_of = |object: u32| graph.references.get(usize::try_from(object).unwrap_or(usize::MAX)).cloned().unwrap_or_default();
        let holds = |held: &[bool], object: u32| held.get(usize::try_from(object).unwrap_or(usize::MAX)).copied().unwrap_or(false);
        let expected: Vec<u32> = (0..count)
            .filter(|object| !delegates.contains(object))
            .filter(|object| delegates.iter().any(|delegate| holds(&is_held, *delegate) && targets_of(*delegate).first() == Some(object)))
            .filter(|object| {
                let mut without = graph.clone();
                for delegate in &delegates {
                    if let Some(targets) = usize::try_from(*delegate).ok().and_then(|place| without.references.get_mut(place)) {
                        targets.retain(|target| target != object);
                    }
                }
                !holds(&without.held_without(&[]), *object)
            })
            .collect();

        // Act
        let found = find(&graph, &delegates, &AnalysisProgress::default());

        // Assert
        prop_assert_eq!(found, Ok(expected));
    }
}
