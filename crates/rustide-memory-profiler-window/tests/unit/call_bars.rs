//! Unit tests for [`CallBars`].

use rustide_heap_snapshot::AllocationEstimate;

use crate::{call_bars::CallBars, call_order::tests::calls};

/// Everything that the calls of the tests have allocated.
const TOTAL: AllocationEstimate = AllocationEstimate { bytes: 30, sample_count: 2 };

/// Covers MEMPROF-092: each call has a bar that is as wide as its share, below the one that calls it.
#[test]
fn new_when_there_is_a_tree_should_give_each_call_its_share() {
    // Arrange
    let tree = calls();

    // Act
    let bars = CallBars::new(&tree, TOTAL, None).expect("there is a tree");

    // Assert
    #[expect(clippy::cast_possible_truncation, reason = "a share is at most 1, so the number is at most 30")]
    let drawn: Vec<(usize, i32)> = bars.chart.parts().iter().map(|part| (part.level, (part.size_share() * 30.0).round() as i32)).collect();
    assert_eq!(drawn, [(1, 30), (2, 30), (3, 20), (3, 10)]);
    assert_eq!((bars.middle, bars.selected, bars.whole), (None, None, TOTAL));
}

/// Covers MEMPROF-092: the call in the middle has the whole width, and only what is below it is drawn.
#[test]
fn new_when_a_call_is_in_the_middle_should_draw_only_what_is_below_it() {
    // Arrange
    let tree = calls();
    let everything = CallBars::new(&tree, TOTAL, None).expect("there is a tree");
    let second = everything.chart.parts().get(1).and_then(|part| part.row);

    // Act
    let bars = CallBars::new(&tree, TOTAL, second).expect("there is such a call");
    let unknown = CallBars::new(&tree, TOTAL, Some(424_242)).err();

    // Assert
    assert_eq!((bars.chart.level_count(), bars.chart.parts().len(), bars.selected), (1, 2, second));
    assert!(unknown.is_some());
}
