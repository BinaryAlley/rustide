//! Unit tests for [`DisplayMap`].

use std::sync::atomic::AtomicBool;

use proptest::prelude::*;
use rustide_text::{ComparedSide, LineIndex, TextComparison, TextSnapshot, TextVersion, WhiteSpaceAtEnds};

use crate::{ComparedRows, DisplayMap, DisplayRow, RowGap, RowRooms, to_float};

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

/// Returns a map of ten lines, all shown, with a gap of five rows below row 3.
fn map_with_gap() -> DisplayMap {
    DisplayMap::new(10, []).with_gap(LineIndex::new(3), 5)
}

/// Covers PEEK-004.
#[test]
fn with_gap_when_a_gap_stands_below_a_row_should_move_only_the_rows_below_it_down() {
    // Arrange
    let display = map_with_gap();

    // Act
    let offsets = [0, 3, 4, 9].map(|row| display.offset_of_row(DisplayRow::new(row), HINT));

    // Assert
    assert_eq!(offsets.map(f32::to_bits), [0.0, 3.0, 9.0, 14.0].map(f32::to_bits));
    assert_eq!(display.gap(), Some(RowGap { row: DisplayRow::new(3), rows: 5 }));
    assert_eq!([3, 4, 9].map(|row| display.gap_rows_above(DisplayRow::new(row))), [0, 5, 5]);
    assert_eq!(display.row_count(), 10, "a gap is no row");
    assert_eq!(DisplayMap::new(10, []).gap(), None);
    assert_eq!(DisplayMap::new(10, []).gap_rows_above(DisplayRow::new(9)), 0);
}

/// Covers PEEK-004.
#[test]
fn with_gap_when_its_line_is_hidden_should_stand_below_the_row_that_shows_it() {
    // Act
    let display = map().with_gap(LineIndex::new(3), 2);

    // Assert
    assert_eq!(display.gap(), Some(RowGap { row: DisplayRow::new(1), rows: 2 }), "lines 2 to 4 show as the row of line 1");
    assert_eq!(map().with_gap(LineIndex::new(99), 2).gap().map(|gap| gap.row), Some(DisplayRow::new(4)), "a line past the end is the last one");
    assert_eq!(map().with_gap(LineIndex::new(3), 0).gap(), None, "a gap without rows is none");
}

/// Covers PEEK-004.
#[test]
fn place_at_when_the_offset_is_in_a_gap_should_give_the_row_above_it() {
    // Arrange
    let display = map_with_gap();
    let cases = [(2.5, 2), (3.0, 3), (3.9, 3), (4.0, 3), (6.5, 3), (8.99, 3), (9.0, 4), (9.5, 4), (14.2, 9)];

    for (offset, row) in cases {
        // Act
        let place = display.place_at(offset, HINT);

        // Assert
        assert_eq!((place.row.get(), place.is_in_hint), (row, false), "{offset}");
    }
}

/// Covers PEEK-004 and REFHINT-004: the hint of the row below a gap stands between the gap and that row.
#[test]
fn place_at_when_a_hint_follows_a_gap_should_find_the_hint_below_the_gap() {
    // Arrange
    let display = DisplayMap::new(10, []).with_hints([4].map(LineIndex::new)).with_gap(LineIndex::new(3), 5);

    // Act
    let (in_gap, in_hint, in_row) = (display.place_at(8.9, HINT), display.place_at(9.5, HINT), display.place_at(9.75, HINT));

    // Assert
    assert_eq!((in_gap.row.get(), in_gap.is_in_hint), (3, false));
    assert_eq!((in_hint.row.get(), in_hint.is_in_hint), (4, true));
    assert_eq!((in_row.row.get(), in_row.is_in_hint), (4, false));
    assert_eq!(display.offset_of_row(DisplayRow::new(4), HINT).to_bits(), 9.75_f32.to_bits());
}

proptest! {
    /// Covers PEEK-004.
    #[test]
    fn place_at_when_a_gap_is_there_should_still_return_the_row_of_an_offset(
        display in map_strategy(),
        (seed, gap_line, gap_rows) in (0_usize..5_000, 0_usize..5_000, 1_usize..60),
        hint_height in 0.5_f32..1.0,
    ) {
        // Arrange
        let display = display.with_gap(LineIndex::new(gap_line), gap_rows);
        let row = DisplayRow::new(seed % display.row_count());
        let top = display.offset_of_row(row, hint_height);

        // Act
        let place = display.place_at(top, hint_height);

        // Assert
        prop_assert_eq!((place.row, place.is_in_hint), (row, false));
        prop_assert_eq!(display.place_at(top + 0.9, hint_height).row, row);
        let gap = display.gap().expect("the gap has rows");
        let below_gap = DisplayRow::new(gap.row.get().saturating_add(1));
        let room = display.offset_of_row(below_gap, hint_height) - display.offset_of_row(gap.row, hint_height);
        prop_assert!(room > 0.99 + to_float(gap.rows), "the gap makes room for its rows: {room}");
        prop_assert_eq!(display.place_at(display.offset_of_row(gap.row, hint_height) + 1.5, hint_height).row, gap.row);
    }
}

/// Returns the rows of the text on `side` when "left" with the lines a to d is compared with the right text b, x, y, c, d: "a" is only at the left, and
/// "x" and "y" are only at the right.
fn compared(side: ComparedSide) -> ComparedRows {
    let (left, right) = (TextSnapshot::new("a\nb\nc\nd", TextVersion::default()), TextSnapshot::new("b\nx\ny\nc\nd", TextVersion::default()));
    let comparison = TextComparison::try_new(&left, &right, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).expect("nobody stops the comparison");
    ComparedRows::new(comparison, side)
}

/// Covers COMPARE-033 and COMPARE-042.
#[test]
fn offset_of_row_when_texts_are_compared_should_make_equal_lines_level_and_both_sides_equally_high() {
    // Arrange
    let left = DisplayMap::new(4, []).with_compared_rows(compared(ComparedSide::Left));
    let right = DisplayMap::new(5, []).with_compared_rows(compared(ComparedSide::Right));

    // Act
    let offsets = |display: &DisplayMap, rows: usize| (0..=rows).map(|row| display.offset_of_row(DisplayRow::new(row), HINT)).collect::<Vec<f32>>();
    let (of_left, of_right) = (offsets(&left, 4), offsets(&right, 5));

    // Assert
    assert_eq!(of_left, [0.0, 1.0, 4.0, 5.0, 6.0], "a, b, c, d and the end");
    assert_eq!(of_right, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0], "b, x, y, c, d and the end");
    assert_eq!((left.row_count(), right.row_count()), (4, 5), "a filler row is no row");
}

/// Covers COMPARE-037.
#[test]
fn offset_of_row_when_the_other_text_has_hints_should_leave_the_same_room() {
    // Arrange
    let hinted = [0, 1, 3].map(LineIndex::new);
    let right = DisplayMap::new(5, []).with_hints(hinted).with_compared_rows(compared(ComparedSide::Right));

    // Act
    let left = DisplayMap::new(4, []).with_compared_rows(compared(ComparedSide::Left).with_hints_beside(right.all_hint_rows()));

    // Assert
    let offsets = |display: &DisplayMap, rows: &[usize]| rows.iter().map(|row| display.offset_of_row(DisplayRow::new(*row), HINT)).collect::<Vec<f32>>();
    assert_eq!(offsets(&left, &[1, 2, 3, 4]), offsets(&right, &[0, 3, 4, 5]), "b, c, d and the end are level");
    assert_eq!(offsets(&left, &[0, 1]), [0.0, 1.75], "the first hint stands above b");
    assert!(!left.has_hint(DisplayRow::new(1)), "the room has no hint in it");
}

/// Covers COMPARE-033.
#[test]
fn place_at_when_a_filler_row_is_there_should_give_the_row_above_it() {
    // Arrange
    let left = DisplayMap::new(4, []).with_compared_rows(compared(ComparedSide::Left));
    let right = DisplayMap::new(5, []).with_compared_rows(compared(ComparedSide::Right));
    let of_left = [(-1.0, 0), (0.5, 0), (1.5, 1), (2.0, 1), (3.9, 1), (4.0, 2), (5.5, 3), (6.5, 4)];
    let of_right = [(0.0, 0), (0.9, 0), (1.0, 0), (2.5, 1), (4.0, 3), (5.9, 4), (7.0, 6)];
    let cases = of_left.map(|case| (&left, case)).into_iter().chain(of_right.map(|case| (&right, case)));

    for (display, (offset, row)) in cases {
        // Act
        let place = display.place_at(offset, HINT);

        // Assert
        assert_eq!((place.row.get(), place.is_in_hint), (row, false), "{offset}");
    }
}

/// Covers COMPARE-033 and COMPARE-037.
#[test]
fn filler_rows_when_called_should_return_the_stretches_in_the_range_with_the_room_of_hints_in_them() {
    // Arrange
    let left = DisplayMap::new(4, []).with_compared_rows(compared(ComparedSide::Left));
    let hinted = DisplayMap::new(5, []).with_hints([2].map(LineIndex::new)).all_hint_rows();
    let with_room = DisplayMap::new(4, []).with_compared_rows(compared(ComparedSide::Left).with_hints_beside(hinted));
    let right = DisplayMap::new(5, []).with_compared_rows(compared(ComparedSide::Right));

    // Act
    let (all, cut, none) = (left.filler_rows(0.0..9.0, HINT), left.filler_rows(3.5..9.0, HINT), left.filler_rows(4.0..9.0, HINT));

    // Assert
    assert_eq!(all, [2.0..4.0]);
    assert_eq!(cut, [3.0..4.0], "only what is in the range is worked out");
    assert_eq!(none, []);
    assert_eq!(right.filler_rows(0.0..9.0, HINT), [0.0..1.0]);
    assert_eq!(with_room.filler_rows(0.0..9.0, HINT), [2.0..4.75]);
    assert_eq!(DisplayMap::new(4, []).filler_rows(0.0..9.0, HINT), [], "a text by itself has none");
}

/// Returns a strategy for the maps of two compared texts of up to 60 short lines, of which the right one has hints.
fn compared_maps() -> impl Strategy<Value = (DisplayMap, DisplayMap, TextComparison)> {
    let text = || prop::collection::vec("[abc]", 1..60).prop_map(|lines| lines.join("\n"));
    (text(), text(), prop::collection::vec(0_usize..60, 0..10)).prop_map(|(left, right, mut hinted)| {
        let (left, right) = (TextSnapshot::new(&left, TextVersion::default()), TextSnapshot::new(&right, TextVersion::default()));
        let comparison = TextComparison::try_new(&left, &right, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).expect("nobody stops the comparison");
        hinted.retain(|line| *line < right.line_count());
        hinted.sort_unstable();
        let of_right = DisplayMap::new(right.line_count(), [])
            .with_hints(hinted.into_iter().map(LineIndex::new))
            .with_compared_rows(ComparedRows::new(comparison.clone(), ComparedSide::Right));
        let beside = ComparedRows::new(comparison.clone(), ComparedSide::Left).with_hints_beside(of_right.all_hint_rows());
        (DisplayMap::new(left.line_count(), []).with_compared_rows(beside), of_right, comparison)
    })
}

proptest! {
    /// Covers COMPARE-033, COMPARE-037 and COMPARE-042.
    #[test]
    fn offset_of_row_when_lines_are_beside_each_other_should_be_the_same_on_both_sides((left, right, comparison) in compared_maps(), hint_height in 0.5_f32..1.0) {
        for row in (0..comparison.row_count()).filter_map(|index| comparison.row(index)) {
            // Act
            let offset = |display: &DisplayMap, line: Option<LineIndex>| line.map(|shown| display.offset_of_row(display.row_of_line(shown), hint_height));
            let (at_left, at_right) = (offset(&left, row.left), offset(&right, row.right));

            // Assert
            prop_assert!(at_left.is_none() || at_right.is_none() || at_left == at_right, "{row:?}: {at_left:?} and {at_right:?}");
            for (display, line, top) in [(&left, row.left, at_left), (&right, row.right, at_right)] {
                if let Some((line, top)) = line.zip(top) {
                    prop_assert_eq!(display.place_at(top, hint_height).row, display.row_of_line(line));
                    prop_assert_eq!(display.place_at(top + 0.9, hint_height).row, display.row_of_line(line));
                }
            }
        }
        let ends = [&left, &right].map(|display| display.offset_of_row(DisplayRow::new(display.row_count()), hint_height));
        prop_assert_eq!(ends[0].to_bits(), ends[1].to_bits());
    }
}

/// Returns `right` with a gap of `rows` rows below its line `line`, and `left` with the same room.
fn with_gap_beside(left: DisplayMap, right: DisplayMap, line: usize, rows: usize) -> (DisplayMap, DisplayMap) {
    let right = right.with_gap(LineIndex::new(line), rows);
    let beside = left.compared_rows().cloned().map(|compared| compared.with_gap_beside(right.gap()));
    (beside.into_iter().fold(left, DisplayMap::with_compared_rows), right)
}

/// Covers COMPARE-037: a gap in one text is room of the same height in the other one, also beside rows that only one of them has.
#[test]
fn offset_of_row_when_the_other_text_has_a_gap_should_leave_the_same_room() {
    // Arrange
    let left = DisplayMap::new(4, []).with_compared_rows(compared(ComparedSide::Left));
    let right = DisplayMap::new(5, []).with_compared_rows(compared(ComparedSide::Right));

    // Act
    let (left, right) = with_gap_beside(left, right, 1, 10);

    // Assert
    let offsets = |display: &DisplayMap, rows: usize| (0..=rows).map(|row| display.offset_of_row(DisplayRow::new(row), HINT)).collect::<Vec<f32>>();
    assert_eq!(offsets(&left, 4), [0.0, 1.0, 14.0, 15.0, 16.0], "a, b, c, d and the end");
    assert_eq!(offsets(&right, 5), [1.0, 2.0, 13.0, 14.0, 15.0, 16.0], "b, x, y, c, d and the end");
    assert_eq!(left.filler_rows(0.0..20.0, HINT), [2.0..14.0], "the room is part of the stretch that it is in");
    assert_eq!([2.5, 9.0, 13.5].map(|offset| right.place_at(offset, HINT).row.get()), [1, 1, 2], "in the gap is the row above it");
}

proptest! {
    /// Covers COMPARE-037 and COMPARE-042: the lines of both texts stay level and are found again wherever the gap is.
    #[test]
    fn offset_of_row_when_one_text_has_a_gap_should_be_the_same_on_both_sides(
        (left, right, comparison) in compared_maps(),
        line in 0_usize..60,
        rows in 1_usize..40,
        hint_height in 0.5_f32..1.0,
    ) {
        let below = line.min(right.row_count().saturating_sub(1));
        let (left, right) = with_gap_beside(left, right, below, rows);
        for row in (0..comparison.row_count()).filter_map(|index| comparison.row(index)) {
            // Act
            let offset = |display: &DisplayMap, shown: Option<LineIndex>| shown.map(|known| display.offset_of_row(display.row_of_line(known), hint_height));
            let (at_left, at_right) = (offset(&left, row.left), offset(&right, row.right));

            // Assert
            prop_assert!(at_left.is_none() || at_right.is_none() || at_left == at_right, "{row:?}: {at_left:?} and {at_right:?}");
            for (display, shown, top) in [(&left, row.left, at_left), (&right, row.right, at_right)] {
                if let Some((known, top)) = shown.zip(top) {
                    prop_assert_eq!(display.place_at(top, hint_height).row, display.row_of_line(known));
                    prop_assert_eq!(display.place_at(top + 0.9, hint_height).row, display.row_of_line(known));
                }
            }
        }
        let ends = [&left, &right].map(|display| display.offset_of_row(DisplayRow::new(display.row_count()), hint_height));
        prop_assert_eq!(ends[0].to_bits(), ends[1].to_bits());
    }
}

/// Covers MERGEEDITOR-026: room above lines moves the rows below it down, and each place in it belongs to the row above.
#[test]
fn place_at_when_there_are_rooms_should_find_the_row_above_each() {
    // Arrange
    let rooms = RowRooms::new([(0, 1), (2, 3), (4, 2)].map(|(line, rows)| (LineIndex::new(line), rows)));
    let display = DisplayMap::new(4, []).with_rooms(rooms);

    // Act
    let offsets: Vec<usize> = (0..5).map(|row| display.gap_rows_above(DisplayRow::new(row)) + row).collect();
    let rows: Vec<usize> = [0.0, 1.0, 2.0, 2.9, 3.0, 5.9, 6.0, 7.5, 8.0, 9.9, 10.0].map(|offset| display.place_at(offset, HINT).row.get()).to_vec();

    // Assert
    assert_eq!(offsets, [1, 2, 6, 7, 10], "room at the end is above what is past it");
    assert_eq!(rows, [0, 0, 1, 1, 1, 1, 2, 3, 3, 3, 4]);
}

/// Covers MERGEEDITOR-026: a hint above a row stands between the room and that row.
#[test]
fn place_at_when_a_row_has_a_room_and_a_hint_should_tell_them_apart() {
    // Arrange
    let display = DisplayMap::new(4, []).with_hints([LineIndex::new(2)]).with_rooms(RowRooms::new([(LineIndex::new(2), 2)]));

    // Act
    let places = [3.9, 4.0, 4.7, 4.75].map(|offset| display.place_at(offset, HINT)).map(|place| (place.row.get(), place.is_in_hint));

    // Assert
    assert_eq!(places, [(1, false), (2, true), (2, true), (2, false)]);
}
