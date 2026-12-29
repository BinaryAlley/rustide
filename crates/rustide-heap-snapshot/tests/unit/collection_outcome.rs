//! Unit tests for [`CollectionOutcome`].

use crate::{AnalysisProgress, CollectionOutcome, HeapSnapshotError, MovedStretch, SnapshotPart, collection_outcome::MemorySpan};

/// Returns the stretch that went from `from` to `to`.
const fn stretch(from: u64, to: u64, length: u64) -> MovedStretch {
    MovedStretch { from, to, length }
}

/// Covers MEMPROF-044: threads tell stretches in any order, and one of the runtime's stretches can end a little inside of the next one.
#[test]
fn new_when_stretches_are_in_any_order_should_sort_and_separate_them() {
    // Arrange
    let survivors = vec![stretch(0x3000, 0x1100, 0x100), stretch(0x2000, 0x1000, 0x110), stretch(0x5000, 0x5000, 0)];

    // Act
    let outcome = CollectionOutcome::new(&[(0x3000, 0x1000), (0x2000, 0x1000), (0x9000, 0)], survivors, &AnalysisProgress::default());

    // Assert
    let outcome = outcome.expect("they fit together");
    assert_eq!(outcome.survivors(), [stretch(0x2000, 0x1000, 0x100), stretch(0x3000, 0x1100, 0x100)]);
    assert_eq!(outcome.cleared(), [MemorySpan { start: 0x1000, end: 0x1200 }, MemorySpan { start: 0x2000, end: 0x4000 }]);
}

/// Covers MEMPROF-044 and MEMPROF-124: what cannot be is refused, and never shown as numbers.
#[test]
fn new_when_stretches_contradict_each_other_should_return_contradiction() {
    let cases = [
        ("two were at the same place", vec![stretch(0x1000, 0x1000, 0x100), stretch(0x1080, 0x3000, 0x100)]),
        ("two are at the same place", vec![stretch(0x1000, 0x5000, 0x100), stretch(0x2000, 0x5080, 0x100)]),
        ("one was told twice", vec![stretch(0x1000, 0x1000, 0x20); 2]),
        ("one was past the end of the memory", vec![stretch(u64::MAX - 8, 0x1000, 0x20)]),
        ("one is past the end of the memory", vec![stretch(0x1000, u64::MAX - 8, 0x20)]),
    ];

    for (case, survivors) in cases {
        // Act
        let result = CollectionOutcome::new(&[(0x1000, 0x1000)], survivors, &AnalysisProgress::default());

        // Assert
        assert!(matches!(result, Err(HeapSnapshotError::Contradiction { part: SnapshotPart::Survivors, .. })), "case: {case}, {result:?}");
    }
    let past_the_end = CollectionOutcome::new(&[(u64::MAX, 2)], Vec::new(), &AnalysisProgress::default());
    assert!(matches!(past_the_end, Err(HeapSnapshotError::Contradiction { .. })), "{past_the_end:?}");
}
