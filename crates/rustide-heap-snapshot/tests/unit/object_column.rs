//! Unit tests for [`ObjectColumn`].

use rustide_testkit::Override;

use crate::{
    AnalysisProgress, HeapObjects, HeapSnapshotError, ObjectColumn, ObjectNumber, ObjectSet, SortDirection,
    fixtures::{HeapGraphFixture, HeapGraphOverrides},
};

#[test]
fn sort_when_called_should_order_by_the_column_and_equal_ones_by_address() {
    // Arrange
    let mut graph_fixture = HeapGraphFixture::default();
    let graph = graph_fixture.create_with(HeapGraphOverrides {
        sizes: Override::Fixed(vec![10, 30, 10, 20]),
        references: Override::Fixed(vec![vec![1], vec![], vec![], vec![2]]),
        roots: Override::Fixed(vec![0, 3]),
        ..HeapGraphOverrides::default()
    });
    let progress = AnalysisProgress::default();
    let (addresses, sizes, tree) = (graph.addresses(), graph.size_arrays(), graph.analyzed().tree);
    let objects = HeapObjects::new(&addresses, &graph.types, sizes.as_sizes(), graph.type_count, &progress).expect("the arrays fit together");
    let set = ObjectSet::from_range(&[2, 0, 3, 1]);
    let retained_size = ObjectColumn::RetainedSize(tree.as_tree());
    let cases = [
        ("address", ObjectColumn::Address, SortDirection::Ascending, [0, 1, 2, 3]),
        ("address backwards", ObjectColumn::Address, SortDirection::Descending, [3, 2, 1, 0]),
        ("size", ObjectColumn::Size, SortDirection::Ascending, [0, 2, 3, 1]),
        ("size backwards", ObjectColumn::Size, SortDirection::Descending, [1, 3, 0, 2]),
        ("retained size", retained_size, SortDirection::Ascending, [2, 1, 3, 0]),
        ("retained size backwards", retained_size, SortDirection::Descending, [0, 1, 3, 2]),
    ];

    for (case, column, direction, expected) in cases {
        // Act
        let sorted = column.sort(&set, &objects, direction, &progress);

        // Assert
        assert_eq!(sorted, Ok(expected.map(ObjectNumber::new).to_vec()), "case: {case}");
    }
}

#[test]
fn sort_when_canceled_should_return_canceled() {
    // Arrange
    let mut graph_fixture = HeapGraphFixture::default();
    let graph = graph_fixture.create();
    let progress = AnalysisProgress::default();
    let (addresses, sizes) = (graph.addresses(), graph.size_arrays());
    let objects = HeapObjects::new(&addresses, &graph.types, sizes.as_sizes(), graph.type_count, &progress).expect("the arrays fit together");
    progress.cancel();

    // Act
    let result = ObjectColumn::Size.sort(&ObjectSet::from_range(&[0]), &objects, SortDirection::Ascending, &progress);

    // Assert
    assert_eq!(result, Err(HeapSnapshotError::Canceled));
}
