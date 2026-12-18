//! Unit tests for [`StatePart`] (specs/shell/reading-long-state.md).

use crate::StatePart;

/// Covers LONGSTATE-011.
#[test]
fn new_when_start_or_count_is_left_out_should_begin_at_0_and_hold_up_to_200_items() {
    // Arrange
    let cases = [(None, None, (0, 200)), (Some(7), None, (7, 200)), (None, Some(5), (0, 5)), (Some(7), Some(5), (7, 5))];

    for (start, count, expected) in cases {
        // Act
        let part = StatePart::new(start, count);

        // Assert
        assert_eq!((part.start(), part.count()), expected, "start: {start:?}, count: {count:?}");
    }
    assert_eq!(StatePart::default(), StatePart::new(None, None));
}

/// Covers LONGSTATE-012.
#[test]
fn new_when_count_is_over_1000_should_hold_1000_items() {
    // Arrange
    let cases = [(0, 0), (1, 1), (999, 999), (1_000, 1_000), (1_001, 1_000), (usize::MAX, 1_000)];

    for (count, expected) in cases {
        // Act
        let part = StatePart::new(Some(3), Some(count));

        // Assert
        assert_eq!((part.start(), part.count()), (3, expected), "count: {count}");
    }
    assert_eq!((StatePart::DEFAULT_COUNT, StatePart::MAXIMUM_COUNT), (200, 1_000));
}

/// Covers LONGSTATE-013 and LONGSTATE-020: the position asked for is kept, however far past any list it is.
#[test]
fn new_when_start_is_large_should_keep_it() {
    for start in [0, 1, 1_000, 1_001, usize::MAX] {
        // Act
        let part = StatePart::new(Some(start), None);

        // Assert
        assert_eq!(part.start(), start);
    }
}
