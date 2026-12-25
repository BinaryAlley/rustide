//! Unit tests for [`HoldingPaths`].

use proptest::prelude::*;
use rustide_testkit::Override;

use crate::{
    AnalysisProgress, HeapSnapshotError, HoldingPaths, ObjectNumber,
    fixtures::{HeapGraphFixture, HeapGraphOverrides, small_heap_graphs},
};

/// What a case is about, the references, the objects that roots hold, and what holds the first object.
type HeldObject = (&'static str, Vec<Vec<u32>>, Vec<u32>, HoldingPaths);

#[test]
fn find_when_called_should_show_the_shared_stretch_and_the_ways_beyond_it() {
    // Arrange
    let mut graph_fixture = HeapGraphFixture::default();
    let numbers = |objects: &[u32]| objects.iter().copied().map(ObjectNumber::new).collect::<Vec<_>>();
    let cases: [HeldObject; 7] = [
        ("nothing holds it", vec![vec![], vec![0]], vec![], HoldingPaths { shared: numbers(&[0]), ways: vec![], has_more: false }),
        ("a root holds it", vec![vec![]], vec![0], HoldingPaths { shared: numbers(&[0]), ways: vec![vec![]], has_more: false }),
        (
            "one chain, and what the object holds itself refers back",
            vec![vec![2], vec![0], vec![0], vec![1]],
            vec![3],
            HoldingPaths { shared: numbers(&[0, 1, 3]), ways: vec![vec![]], has_more: false },
        ),
        (
            "a short and a long way behind one object",
            vec![vec![], vec![0], vec![1], vec![1], vec![3]],
            vec![2, 4],
            HoldingPaths { shared: numbers(&[0, 1]), ways: vec![numbers(&[2]), numbers(&[3, 4])], has_more: false },
        ),
        (
            "two ways that meet again in an object that every path has",
            vec![vec![], vec![0], vec![0], vec![1, 2]],
            vec![3],
            HoldingPaths { shared: numbers(&[0]), ways: vec![numbers(&[1, 3]), numbers(&[2, 3])], has_more: false },
        ),
        (
            "held by an object at once and by what that object holds",
            vec![vec![], vec![0], vec![0, 1]],
            vec![2],
            HoldingPaths { shared: numbers(&[0]), ways: vec![numbers(&[2]), numbers(&[1, 2])], has_more: false },
        ),
        (
            "more ways than are shown",
            vec![vec![], vec![0], vec![0], vec![0], vec![0], vec![0], vec![0]],
            vec![6, 5, 4, 3, 2, 1],
            HoldingPaths { shared: numbers(&[0]), ways: (1..=5).map(|holder| numbers(&[holder])).collect(), has_more: true },
        ),
    ];

    for (case, references, roots, expected) in cases {
        let overrides = HeapGraphOverrides { references: Override::Fixed(references), roots: Override::Fixed(roots), ..HeapGraphOverrides::default() };
        let analyzed = graph_fixture.create_with(overrides).analyzed();

        // Act
        let paths = analyzed.holding_paths(0, &AnalysisProgress::default());

        // Assert
        assert_eq!(paths, Ok(expected), "case: {case}");
    }
}

#[test]
fn find_when_a_chain_is_a_million_long_should_return_all_of_it() {
    // Arrange
    let mut graph_fixture = HeapGraphFixture::default();
    let targets = |object: u32| if object == 0 { vec![] } else { vec![object - 1, 999_999] };
    let overrides = HeapGraphOverrides {
        references: Override::Fixed((0..1_000_000).map(targets).collect()),
        roots: Override::Fixed(vec![999_999]),
        ..HeapGraphOverrides::default()
    };
    let analyzed = graph_fixture.create_with(overrides).analyzed();

    // Act
    let paths = analyzed.holding_paths(0, &AnalysisProgress::default()).expect("nobody cancels");

    // Assert
    assert!(paths.shared.iter().copied().map(ObjectNumber::get).eq(0..1_000_000), "the stretch has {} objects", paths.shared.len());
    assert_eq!((paths.ways, paths.has_more), (vec![vec![]], false));
}

#[test]
fn find_when_canceled_should_return_canceled() {
    // Arrange
    let mut graph_fixture = HeapGraphFixture::default();
    let analyzed = graph_fixture.create().analyzed();
    let progress = AnalysisProgress::default();
    progress.cancel();

    // Act
    let result = analyzed.holding_paths(0, &progress);

    // Assert
    assert_eq!(result, Err(HeapSnapshotError::Canceled));
}

proptest! {
    #[test]
    fn find_when_graph_is_small_should_agree_with_the_simple_way(graph in small_heap_graphs()) {
        // Arrange
        let analyzed = graph.analyzed();

        for object in (0_u32..).take(graph.sizes.len()) {
            // Act
            let paths = analyzed.holding_paths(object, &AnalysisProgress::default());

            // Assert
            prop_assert_eq!(paths, Ok(graph.holding_paths(object)), "object {}", object);
        }
    }
}
