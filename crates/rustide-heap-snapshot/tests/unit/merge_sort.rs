//! Unit tests for [`merge_sort`].

use rustide_testkit::DeterministicRandom;

use crate::{AnalysisProgress, HeapSnapshotError, merge_sort::merge_sort};

#[test]
fn merge_sort_when_there_are_more_items_than_one_run_should_put_all_in_order() {
    // Arrange
    let mut random = DeterministicRandom::default();
    let progress = AnalysisProgress::default();
    let cases = [("none", 0), ("one", 1), ("one run", 1_000), ("several runs, the last one short", 700_001)];

    for (case, count) in cases {
        let items: Vec<(u64, u32)> = (0..count).map(|number| (random.u64_in(0..=5_000), number)).collect();
        let mut expected = items.clone();
        expected.sort_unstable();

        // Act
        let sorted = merge_sort(items, &progress).expect("nobody cancels");

        // Assert
        assert!(sorted == expected, "case: {case}");
    }
}

#[test]
fn merge_sort_when_canceled_should_return_canceled() {
    // Arrange
    let progress = AnalysisProgress::default();
    progress.cancel();

    // Act
    let result = merge_sort(vec![2, 1], &progress);

    // Assert
    assert_eq!(result, Err(HeapSnapshotError::Canceled));
}
