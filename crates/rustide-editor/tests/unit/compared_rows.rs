//! Unit tests for [`ComparedRows`].

use std::sync::atomic::AtomicBool;

use rustide_text::{ByteOffset, ComparedSide, LineEnding, LineIndex, TextComparison, TextEdit, TextSnapshot, TextVersion, WhiteSpaceAtEnds};

use crate::{ComparedRows, DisplayRow, EditorModel, EditorSettings, RowArrangement, RowGap};

/// Returns the model of `right`, whose rows are placed beside those of `left`.
fn compared_model(left: &str, right: &str) -> EditorModel {
    let mut model = EditorModel::new(right, LineEnding::LineFeed, EditorSettings::default());
    let left = TextSnapshot::new(left, TextVersion::default());
    let comparison =
        TextComparison::try_new(&left, &model.snapshot(), WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).expect("nobody stops the comparison");
    model.set_compared_rows(Some(ComparedRows::new(comparison, ComparedSide::Right)));
    model
}

/// Returns how far down each row of `model` is.
fn offsets(model: &EditorModel) -> Vec<f32> {
    let display = model.outlining().display_map();
    (0..display.row_count()).map(|row| display.offset_of_row(DisplayRow::new(row), 0.75)).collect()
}

#[test]
fn row_at_when_a_row_has_no_line_here_should_return_the_one_above_it() {
    // Arrange
    let model = compared_model("a\nb\nc", "b\nx\nc");
    let rows = model.outlining().display_map().compared_rows().expect("the text is compared").clone();

    // Act
    let shown: Vec<usize> = (0..6).map(|place| rows.row_at(place).get()).collect();

    // Assert
    assert_eq!(shown, [0, 0, 1, 2, 3, 4], "no row stands above the first filler row, and the rows go on behind the end");
    assert_eq!([0, 1, 2, 3, 4].map(|place| rows.is_filler(place)), [true, false, false, false, false]);
    assert_eq!(rows.side(), ComparedSide::Right);
}

/// Covers COMPARE-050.
#[test]
fn set_compared_rows_when_the_text_is_edited_should_keep_the_rows_beside_the_lines_they_were_beside() {
    // Arrange
    let mut model = compared_model("a\nb\nc\nd", "b\nc\nd");
    let before = offsets(&model);

    // Act
    model.replace_text(vec![TextEdit::insert(ByteOffset::new(1), "!\nnew")], None).expect("the place is in the text");

    // Assert
    assert_eq!(before, [1.0, 2.0, 3.0]);
    assert_eq!(offsets(&model), [1.0, 2.0, 3.0, 4.0]);
}

/// Covers COMPARE-050 and COMPARE-049.
#[test]
fn set_compared_rows_when_the_edits_of_another_view_are_followed_should_keep_the_rows_too() {
    // Arrange
    let mut model = compared_model("a\nb\nc\nd", "b\nc\nd");

    // Act
    model.follow_edits(vec![TextEdit::insert(ByteOffset::new(1), "!\nnew")]).expect("the place is in the text");

    // Assert
    assert_eq!(offsets(&model), [1.0, 2.0, 3.0, 4.0]);
}

#[test]
fn set_compared_rows_when_there_are_none_any_more_should_place_the_rows_by_themselves() {
    // Arrange
    let mut model = compared_model("a\nb", "b");

    // Act
    model.set_compared_rows(None);

    // Assert
    assert_eq!(offsets(&model), [0.0]);
}

/// Covers COMPARE-053.
#[test]
fn place_of_when_the_rows_are_joined_should_leave_room_for_the_removed_lines_above_the_added_ones() {
    // Arrange
    let mut model = compared_model("a\nb\nc\nd", "a\nx\nd");
    let rows = model.outlining().display_map().compared_rows().expect("the text is compared").clone();
    let left = rows.clone().on_side(ComparedSide::Left).with_arrangement(RowArrangement::Joined);

    // Act
    model.set_compared_rows(Some(rows.with_arrangement(RowArrangement::Joined)));

    // Assert
    assert_eq!(offsets(&model), [0.0, 3.0, 4.0], "b and c are above x");
    assert_eq!([0, 1, 2, 3].map(|line| left.place_of(DisplayRow::new(line))), [0, 1, 2, 4], "x is above d");
}

/// Covers COMPARE-054.
#[test]
fn compared_lines_at_when_the_rows_are_joined_should_return_the_lines_of_either_text() {
    // Arrange
    let mut right = compared_model("a\nold\nb", "a\nnew\nb");
    let rows = right.outlining().display_map().compared_rows().cloned().map(|rows| rows.with_arrangement(RowArrangement::Joined));
    right.set_compared_rows(rows);

    // Act
    let found = [0.5, 1.5, 2.5, 3.5, 99.0].map(|offset| right.outlining().display_map().compared_lines_at(offset, 0.0));

    // Assert
    let lines = found.map(|row| row.map(|row| (row.left.map(LineIndex::get), row.right.map(LineIndex::get))));
    let last = Some((Some(2), Some(2)));
    assert_eq!(lines, [Some((Some(0), Some(0))), Some((Some(1), None)), Some((None, Some(1))), last, last], "below the last row are its lines");
}

#[test]
fn place_of_when_a_text_is_alone_should_leave_no_room() {
    // Arrange
    let mut model = compared_model("a\nb\nc\nd", "a\nx\nd");
    let rows = model.outlining().display_map().compared_rows().expect("the text is compared").clone();
    let beside = rows.with_hints_beside([DisplayRow::new(1)].into()).with_gap_beside(Some(RowGap { row: DisplayRow::new(1), rows: 5 }));

    // Act
    model.set_compared_rows(Some(beside.with_arrangement(RowArrangement::Alone)));

    // Assert
    assert_eq!(offsets(&model), [0.0, 1.0, 2.0]);
    assert_eq!(model.outlining().display_map().filler_rows(0.0..9.0, 0.75), Vec::new());
}
