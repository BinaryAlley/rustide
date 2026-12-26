//! Unit tests for [`ComparedRows`].

use std::sync::atomic::AtomicBool;

use rustide_text::{
    ByteOffset, ComparedSide, ComparisonSummary, FoldedLines, LineEnding, LineIndex, TextComparison, TextEdit, TextSnapshot, TextVersion, WhiteSpaceAtEnds,
};

use crate::{ComparedRows, DisplayRow, EditorModel, EditorSettings, Movement, RowArrangement, RowGap, Selection, SelectionMode};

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

/// Returns the text of 30 lines in which those with the numbers in `changed` have another text, and a line more below the one with the number `more`.
fn numbered(changed: &[usize], more: Option<usize>) -> String {
    let line = |number: usize| {
        let text = if changed.contains(&number) { format!("changed {number}") } else { format!("line {number}") };
        if more == Some(number) { format!("{text}\nmore") } else { text }
    };
    (0..30).map(line).collect::<Vec<_>>().join("\n")
}

/// Returns the model of a text whose line 10 differs from the left one and has another line below it, with the summary shown in `arrangement`.
fn summarized_model(arrangement: RowArrangement) -> EditorModel {
    let mut model = compared_model(&numbered(&[], None), &numbered(&[10], Some(10)));
    let rows = model.outlining().display_map().compared_rows().expect("the text is compared").clone();
    model.set_compared_rows(Some(rows.with_arrangement(arrangement).with_summary(Some(ComparisonSummary::default()))));
    model
}

/// Returns the lines that the rows of `model` show.
fn shown_lines(model: &EditorModel) -> Vec<usize> {
    let display = model.outlining().display_map();
    (0..display.row_count()).map(|row| display.line_of_row(DisplayRow::new(row)).get()).collect()
}

/// Covers COMPARE-055.
#[test]
fn with_summary_when_lines_are_far_from_a_difference_should_show_one_row_for_them() {
    for arrangement in [RowArrangement::Beside, RowArrangement::Joined, RowArrangement::Alone] {
        // Arrange
        let model = summarized_model(arrangement);
        let display = model.outlining().display_map();

        // Act
        let lines = shown_lines(&model);

        // Assert
        assert_eq!(lines, [0, 7, 8, 9, 10, 11, 12, 13, 14, 15], "{arrangement:?}");
        assert_eq!(display.folded_at(LineIndex::new(3)), Some(FoldedLines { first: LineIndex::new(0), count: 7 }), "{arrangement:?}");
        assert_eq!([0, 3, 7, 15, 30].map(|line| display.row_of_line(LineIndex::new(line)).get()), [0, 0, 1, 9, 9], "{arrangement:?}");
        assert_eq!([0, 3, 7, 14, 15].map(|line| display.is_hidden(LineIndex::new(line))), [true, true, false, false, true], "{arrangement:?}");
        let found: Vec<usize> = (0..10).map(|row| display.place_at(display.offset_of_row(DisplayRow::new(row), 0.75) + 0.5, 0.75).row.get()).collect();
        assert_eq!(found, (0..10).collect::<Vec<_>>(), "{arrangement:?}");
        let below = display.offset_of_row(DisplayRow::new(10), 0.75);
        let above = display.offset_of_row(DisplayRow::new(9), 0.75);
        assert!((below - above - 1.0).abs() < f32::EPSILON, "{arrangement:?}: nothing is below the last row");
    }
}

/// Covers COMPARE-055.
#[test]
fn with_summary_when_both_texts_have_it_should_keep_their_rows_level() {
    // Arrange
    let model = summarized_model(RowArrangement::Beside);
    let rows = model.outlining().display_map().compared_rows().expect("the text is compared").clone();

    // Act
    let mut left = EditorModel::new(&numbered(&[], None), LineEnding::LineFeed, EditorSettings::default());
    left.set_compared_rows(Some(rows.on_side(ComparedSide::Left)));

    // Assert
    let left_offsets = offsets(&left);
    assert_eq!(shown_lines(&left), [0, 7, 8, 9, 10, 11, 12, 13, 14]);
    assert_eq!(offsets(&model), [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0]);
    assert_eq!(left_offsets, [0.0, 1.0, 2.0, 3.0, 4.0, 6.0, 7.0, 8.0, 9.0], "the line that only the right text has leaves room");
}

/// Covers COMPARE-055.
#[test]
fn show_folded_lines_when_a_line_is_hidden_should_show_those_around_it_through_later_edits() {
    // Arrange
    let mut model = summarized_model(RowArrangement::Beside);

    // Act
    let was_hidden = [model.show_folded_lines(LineIndex::new(3)), model.show_folded_lines(LineIndex::new(3)), model.show_folded_lines(LineIndex::new(12))];

    // Assert
    assert_eq!(was_hidden, [true, false, false]);
    model.replace_text(vec![TextEdit::insert(ByteOffset::new(0), "new\n")], None).expect("the start is in the text");
    assert_eq!(shown_lines(&model), (0..=16).collect::<Vec<_>>());
}

/// Covers COMPARE-055.
#[test]
fn move_caret_when_lines_are_folded_should_take_them_as_one_row() {
    // Arrange
    let mut model = summarized_model(RowArrangement::Beside);
    let mut go = |line: usize, movement: Movement| {
        let start = model.snapshot().line_start(LineIndex::new(line)).expect("the line is in the text");
        model.set_selection(Selection::caret(ByteOffset::new(start.get() + 2)));
        model.move_caret(movement, SelectionMode::Move);
        let (snapshot, head) = (model.snapshot(), model.selection().head);
        let reached = snapshot.line_of(head);
        (reached.get(), head.get() - snapshot.line_start(reached).expect("the line is in the text").get())
    };
    let cases = [
        ("down to the row", 14, Movement::Down, (15, 0)),
        ("up to the row", 7, Movement::Up, (0, 0)),
        ("down from it", 3, Movement::Down, (7, 2)),
        ("right from it", 3, Movement::Right, (7, 0)),
        ("a word to the left from it", 5, Movement::WordLeft, (0, 0)),
        ("to its end", 3, Movement::LineEnd, (0, 0)),
    ];

    for (case, line, movement, expected) in cases {
        // Act
        let place = go(line, movement);

        // Assert
        assert_eq!(place, expected, "case: {case}");
    }
}
