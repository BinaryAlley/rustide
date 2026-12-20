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

/// The height of a hint in the tests, in line heights.
const HINT: f32 = 0.75;

/// Returns the map of ten lines with hints above the lines 0, 1, 3, 6, 6 and 9, of which line 3 is hidden: above the rows 0, 1, 3 and 4.
fn map_with_hints() -> DisplayMap {
    map().with_hints([0, 1, 3, 6, 6, 9].map(LineIndex::new))
}

/// Covers REFHINT-001 and REFHINT-005.
#[test]
fn with_hints_when_lines_are_hidden_should_leave_their_hints_out_and_count_no_row() {
    // Act
    let display = map_with_hints();

    // Assert
    let all = DisplayRow::new(0)..DisplayRow::new(display.row_count());
    assert_eq!(display.hint_rows(all), [0, 1, 3, 4].map(DisplayRow::new));
    assert_eq!(display.hint_rows(DisplayRow::new(1)..DisplayRow::new(4)), [1, 3].map(DisplayRow::new));
    assert_eq!([0, 1, 2, 3, 4].map(|row| display.has_hint(DisplayRow::new(row))), [true, true, false, true, true]);
    assert_eq!(display.row_count(), map().row_count(), "REFHINT-004: a hint is no row");
    assert_eq!(display.row_of_line(LineIndex::new(9)), map().row_of_line(LineIndex::new(9)));
}

/// Covers REFHINT-003.
#[test]
fn offset_of_row_when_there_are_hints_should_leave_room_for_those_above() {
    // Arrange
    let display = map_with_hints();

    // Act
    let offsets = [0, 1, 2, 3, 4].map(|row| display.offset_of_row(DisplayRow::new(row), HINT));

    // Assert
    assert_eq!(offsets.map(f32::to_bits), [0.75, 2.5, 3.5, 5.25, 7.0].map(f32::to_bits));
    assert_eq!(map().offset_of_row(DisplayRow::new(4), HINT).to_bits(), 4.0_f32.to_bits(), "without hints it is the row");
}

/// Covers REFHINT-004.
#[test]
fn place_at_when_called_should_tell_hints_from_rows() {
    // Arrange
    let display = map_with_hints();
    let cases = [(-1.0, 0, true), (0.0, 0, true), (0.74, 0, true), (0.75, 0, false), (1.74, 0, false), (1.75, 1, true), (2.5, 1, false), (3.5, 2, false)];
    let last = [(4.5, 3, true), (6.24, 3, false), (6.25, 4, true), (7.0, 4, false), (9.5, 6, false)];

    for (offset, row, is_in_hint) in cases.into_iter().chain(last) {
        // Act
        let place = display.place_at(offset, HINT);

        // Assert
        assert_eq!((place.row.get(), place.is_in_hint), (row, is_in_hint), "{offset}");
    }
}

/// Returns a strategy for the map of 5,000 lines with collapsed regions and hints in it.
fn map_strategy() -> impl Strategy<Value = DisplayMap> {
    let hidden = prop::collection::vec((0_usize..5_000, 0_usize..50), 0..=40);
    let hints = prop::collection::vec(0_usize..5_000, 0..=1_000);
    (hidden, hints).prop_map(|(mut hidden, mut hints)| {
        hidden.sort_unstable();
        hints.sort_unstable();
        let ranges = hidden.into_iter().map(|(start, length)| LineIndex::new(start)..=LineIndex::new(start + length));
        DisplayMap::new(5_000, ranges).with_hints(hints.into_iter().map(LineIndex::new))
    })
}

proptest! {
    #[test]
    fn place_at_when_given_the_offset_of_a_row_should_return_that_row(display in map_strategy(), seed in 0_usize..5_000, hint_height in 0.5_f32..1.0) {
        // Arrange
        let row = DisplayRow::new(seed % display.row_count());
        let top = display.offset_of_row(row, hint_height);

        // Act
        let place = display.place_at(top, hint_height);

        // Assert
        prop_assert_eq!((place.row, place.is_in_hint), (row, false));
        prop_assert_eq!(display.place_at(top + 0.9, hint_height).row, row);
        let above = display.place_at(top - 0.1, hint_height);
        prop_assert_eq!(above.is_in_hint, display.has_hint(row));
        let expected = if above.is_in_hint { row.get() } else { row.get().saturating_sub(1) };
        prop_assert_eq!(above.row.get(), expected);
    }
}
