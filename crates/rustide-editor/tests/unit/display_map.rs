//! Unit tests for [`DisplayMap`].

use proptest::prelude::*;
use rustide_text::LineIndex;

use crate::{DisplayMap, DisplayRow};

/// Returns a map of ten lines with lines 2 to 4 and 7 to 8 hidden.
fn map() -> DisplayMap {
    DisplayMap::new(10, [LineIndex::new(7)..=LineIndex::new(8), LineIndex::new(2)..=LineIndex::new(4)])
}

#[test]
fn row_count_when_lines_are_hidden_should_leave_them_out() {
    // Act
    let count = map().row_count();

    // Assert
    assert_eq!(count, 5);
    assert_eq!(DisplayMap::new(3, []).row_count(), 3);
}

#[test]
fn line_of_row_when_called_should_skip_hidden_lines() {
    // Arrange
    let display = map();

    // Act
    let lines: Vec<usize> = (0..7).map(|row| display.line_of_row(DisplayRow::new(row)).get()).collect();

    // Assert
    assert_eq!(lines, [0, 1, 5, 6, 9, 9, 9]);
}

#[test]
fn row_of_line_when_a_line_is_hidden_should_give_the_row_above_it() {
    // Arrange
    let display = map();

    // Act
    let rows: Vec<usize> = (0..10).map(|line| display.row_of_line(LineIndex::new(line)).get()).collect();

    // Assert
    assert_eq!(rows, [0, 1, 1, 1, 1, 2, 3, 3, 3, 4]);
    assert!(display.is_hidden(LineIndex::new(3)) && !display.is_hidden(LineIndex::new(5)));
}

#[test]
fn new_when_ranges_overlap_or_touch_should_merge_them() {
    // Arrange
    let hidden = [
        LineIndex::new(2)..=LineIndex::new(5),
        LineIndex::new(3)..=LineIndex::new(4),
        LineIndex::new(6)..=LineIndex::new(6),
        LineIndex::new(8)..=LineIndex::new(20),
    ];

    // Act
    let display = DisplayMap::new(10, hidden);

    // Assert
    assert_eq!(display.row_count(), 3);
    assert_eq!(display.line_of_row(DisplayRow::new(2)).get(), 7);
}

/// Returns a line count and hidden ranges inside it. Hidden ranges start after the first line, as a collapsed region's
/// header line always stays visible above them.
fn lines_with_hidden_ranges() -> impl Strategy<Value = (usize, Vec<(usize, usize)>)> {
    (2_usize..200).prop_flat_map(|line_count| (Just(line_count), prop::collection::vec((1..line_count, 0_usize..20), 0..8)))
}

proptest! {
    #[test]
    fn row_of_line_when_the_line_is_visible_should_invert_line_of_row((line_count, ranges) in lines_with_hidden_ranges()) {
        // Arrange
        let display = DisplayMap::new(line_count, ranges.iter().map(|(start, length)| LineIndex::new(*start)..=LineIndex::new(start + length)));

        // Act
        let round_trips: Vec<(usize, usize)> =
            (0..display.row_count()).map(|row| (row, display.row_of_line(display.line_of_row(DisplayRow::new(row))).get())).collect();

        // Assert
        for (row, back) in round_trips {
            prop_assert_eq!(row, back);
        }
        prop_assert_eq!((0..line_count).filter(|line| !display.is_hidden(LineIndex::new(*line))).count(), display.row_count());
    }
}
