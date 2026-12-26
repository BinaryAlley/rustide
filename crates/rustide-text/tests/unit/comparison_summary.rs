//! Unit tests for [`ComparisonSummary`]: which equal lines the summary of a comparison hides (COMPARE-055).

use std::sync::atomic::AtomicBool;

use proptest::prelude::*;

use crate::{
    ByteOffset, ComparedRow, ComparedSide, ComparisonOrder, ComparisonSummary, FoldedLines, LineIndex, TextBuffer, TextComparison, TextEdit, TextSnapshot,
    TextVersion, WhiteSpaceAtEnds,
};

/// Every order in which the lines of two compared texts follow each other.
const ORDERS: [ComparisonOrder; 4] =
    [ComparisonOrder::Lines(ComparedSide::Left), ComparisonOrder::Lines(ComparedSide::Right), ComparisonOrder::Rows, ComparisonOrder::JoinedRows];

/// Compares two texts to the end.
fn compare(left: &str, right: &str) -> TextComparison {
    let (left, right) = (TextSnapshot::new(left, TextVersion::default()), TextSnapshot::new(right, TextVersion::default()));
    TextComparison::try_new(&left, &right, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).expect("nobody stops the comparison")
}

/// Returns a text of `count` lines that all differ, those with the numbers in `changed` with another text.
fn numbered(count: usize, changed: &[usize]) -> String {
    let lines: Vec<String> = (0..count).map(|line| if changed.contains(&line) { format!("changed {line}") } else { format!("line {line}") }).collect();
    lines.join("\n")
}

/// Returns, for each place in `order`, whether the line there is not shown. This looks at every row, as the summary must not.
fn hidden_places(comparison: &TextComparison, order: ComparisonOrder) -> Vec<bool> {
    let rows: Vec<ComparedRow> = (0..comparison.row_count()).filter_map(|row| comparison.row(row)).collect();
    let mut are_hidden = vec![false; rows.len()];
    let mut start = 0;
    while start < rows.len() {
        let end = (start..rows.len()).find(|row| !rows[*row].is_equal).unwrap_or(rows.len());
        let first = if start == 0 { 0 } else { start + 3 };
        let last = if end == rows.len() { end } else { end.saturating_sub(3) };
        if first + 1 < last {
            are_hidden[first + 1..last].fill(true);
        }
        start = end + 1;
    }
    let flag_of = |row: usize| are_hidden[row];
    match order {
        ComparisonOrder::Rows => are_hidden,
        ComparisonOrder::Lines(side) => {
            (0..comparison.text(side).line_count()).map(|line| comparison.row_of(side, LineIndex::new(line)).is_some_and(flag_of)).collect()
        }
        ComparisonOrder::JoinedRows => (0..comparison.joined_row_count())
            .filter_map(|place| comparison.joined_row(place))
            .map(|row| {
                let (side, line) =
                    row.right.map(|line| (ComparedSide::Right, line)).or_else(|| row.left.map(|line| (ComparedSide::Left, line))).expect("a line");
                comparison.row_of(side, line).is_some_and(flag_of)
            })
            .collect(),
    }
}

/// Checks that `summary` shows in each order what [`hidden_places`] leaves, and finds each place again.
fn check_places(summary: &ComparisonSummary, comparison: &TextComparison) -> Result<(), TestCaseError> {
    for order in ORDERS {
        let hidden = hidden_places(comparison, order);
        let mut shown = 0;
        for (place, is_hidden) in hidden.iter().enumerate() {
            let expected = if *is_hidden { shown - 1 } else { shown };
            prop_assert_eq!(summary.shown_place(comparison, order, place), expected, "{:?} {}", order, place);
            if !is_hidden {
                prop_assert_eq!(summary.place_shown(comparison, order, shown), place, "{:?} {}", order, shown);
                shown += 1;
            }
        }
        prop_assert_eq!(summary.shown_place(comparison, order, hidden.len()), shown, "the end of {:?}", order);
        prop_assert_eq!(summary.place_shown(comparison, order, shown), hidden.len(), "the end of {:?}", order);
    }
    Ok(())
}

/// Lines that are often equal, joined by line feeds.
fn texts() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(vec!["a", "a", "a", "b", ""]), 0..40).prop_map(|lines| lines.join("\n"))
}

/// Edits of a text: at which part of it, how many characters each takes, and what it puts there.
fn edits() -> impl Strategy<Value = Vec<(usize, usize, &'static str)>> {
    prop::collection::vec((0_usize..80, 0_usize..12, prop::sample::select(vec!["", "x", "\n", "a\nb\nc"])), 0..5)
}

/// Returns a buffer of `text` with `edits` applied one after the other.
fn edited(text: &str, edits: &[(usize, usize, &str)]) -> TextBuffer {
    let mut buffer = TextBuffer::new(text);
    for (place, count, replacement) in edits {
        // All characters of these texts are of one byte.
        let length = buffer.snapshot().length().get();
        let start = place % (length + 1);
        let range = ByteOffset::new(start)..ByteOffset::new((start + count).min(length));
        buffer.apply(&[TextEdit::new(range, *replacement)]).expect("the range is in the text");
    }
    buffer
}

#[test]
fn folded_at_when_lines_are_far_from_a_difference_should_tell_how_many_are_hidden() {
    // Arrange
    let comparison = compare(&numbered(40, &[]), &numbered(40, &[10, 30]));
    let summary = ComparisonSummary::default();
    let cases = [
        ("at the start of the texts", 0, Some((0, 7))),
        ("the last hidden one there", 6, Some((0, 7))),
        ("three lines above a difference", 7, None),
        ("in a difference", 10, None),
        ("three lines below it", 13, None),
        ("between two", 20, Some((14, 13))),
        ("at the end of the texts", 39, Some((34, 6))),
        ("past the end", 40, None),
    ];

    for (case, line, expected) in cases {
        // Act
        let folded = summary.folded_at(&comparison, ComparedSide::Right, LineIndex::new(line));

        // Assert
        assert_eq!(folded, expected.map(|(first, count)| FoldedLines { first: LineIndex::new(first), count }), "case: {case}");
    }
}

#[test]
fn folded_at_when_a_single_line_is_left_between_should_hide_nothing() {
    // Arrange
    let one_left = compare(&numbered(20, &[]), &numbered(20, &[4, 12]));
    let two_left = compare(&numbered(20, &[]), &numbered(20, &[4, 13]));
    let summary = ComparisonSummary::default();

    // Act
    let folded = [&one_left, &two_left].map(|comparison| summary.folded_at(comparison, ComparedSide::Left, LineIndex::new(8)));

    // Assert
    assert_eq!(folded, [None, Some(FoldedLines { first: LineIndex::new(8), count: 2 })]);
}

#[test]
fn folded_at_when_the_texts_are_equal_should_hide_all_in_one_row() {
    // Arrange
    let comparison = compare(&numbered(9, &[]), &numbered(9, &[]));
    let summary = ComparisonSummary::default();

    // Act
    let folded = summary.folded_at(&comparison, ComparedSide::Right, LineIndex::new(5));

    // Assert
    assert_eq!(folded, Some(FoldedLines { first: LineIndex::new(0), count: 9 }));
    assert_eq!(summary.shown_place(&comparison, ComparisonOrder::Rows, 9), 1);
}

#[test]
fn opened_at_when_a_line_is_hidden_should_show_its_stretch_alone() {
    // Arrange
    let comparison = compare(&numbered(60, &[]), &numbered(60, &[10, 30, 50]));
    let summary = ComparisonSummary::default();

    // Act
    let opened = summary.opened_at(&comparison, ComparedSide::Right, LineIndex::new(20)).expect("the line is hidden");

    // Assert
    let folded = |line: usize| opened.folded_at(&comparison, ComparedSide::Right, LineIndex::new(line)).is_some();
    assert_eq!([5, 14, 20, 26, 40, 58].map(folded), [true, false, false, false, true, true]);
    assert!(opened.opened_at(&comparison, ComparedSide::Left, LineIndex::new(20)).is_none(), "it is open already");
    let twice = opened.opened_at(&comparison, ComparedSide::Left, LineIndex::new(2)).expect("the line is hidden");
    for order in ORDERS {
        // Seven lines were one row at the start, and thirteen in the middle.
        assert_eq!(opened.shown_place(&comparison, order, 40 + extra(order, 2)), opened_place(&summary, &comparison, order) + 12, "{order:?}");
        assert_eq!(twice.shown_place(&comparison, order, 40 + extra(order, 2)), opened_place(&summary, &comparison, order) + 18, "{order:?}");
        let place = twice.shown_place(&comparison, order, 20 + extra(order, 1));
        assert_eq!(twice.place_shown(&comparison, order, place), 20 + extra(order, 1), "{order:?}");
    }
}

/// Returns how many rows more there are in `order` above a line below `differences` changed lines.
fn extra(order: ComparisonOrder, differences: usize) -> usize {
    if order == ComparisonOrder::JoinedRows { differences } else { 0 }
}

/// Returns where `summary` shows the line 40 below two changed lines.
fn opened_place(summary: &ComparisonSummary, comparison: &TextComparison, order: ComparisonOrder) -> usize {
    summary.shown_place(comparison, order, 40 + extra(order, 2))
}

#[test]
fn for_comparison_when_a_difference_comes_into_an_open_stretch_should_keep_both_parts_open() {
    // Arrange
    let before = compare(&numbered(60, &[]), &numbered(60, &[10, 50]));
    let opened = ComparisonSummary::default().opened_at(&before, ComparedSide::Right, LineIndex::new(30)).expect("the line is hidden");
    let after = compare(&numbered(60, &[]), &numbered(60, &[10, 30, 50]));

    // Act
    let followed = opened.for_comparison(&after);

    // Assert
    let folded = |line: usize| followed.folded_at(&after, ComparedSide::Right, LineIndex::new(line)).is_some();
    assert_eq!([3, 20, 40, 58].map(folded), [true, false, false, true]);
}

#[test]
fn for_comparison_when_a_difference_beside_an_open_stretch_goes_should_keep_all_of_it_open() {
    // Arrange
    let before = compare(&numbered(60, &[]), &numbered(60, &[10, 30, 50]));
    let opened = ComparisonSummary::default().opened_at(&before, ComparedSide::Right, LineIndex::new(20)).expect("the line is hidden");
    let after = compare(&numbered(60, &[]), &numbered(60, &[10, 50]));

    // Act
    let followed = opened.for_comparison(&after);

    // Assert
    let folded = |line: usize| followed.folded_at(&after, ComparedSide::Right, LineIndex::new(line)).is_some();
    assert_eq!([3, 20, 40, 58].map(folded), [true, false, false, true]);
}

#[test]
fn has_same_open_when_the_same_lines_were_opened_should_hold() {
    // Arrange
    let comparison = compare(&numbered(60, &[]), &numbered(60, &[10, 30, 50]));
    let opened_at = |side: ComparedSide, line: usize| ComparisonSummary::default().opened_at(&comparison, side, LineIndex::new(line)).expect("it is hidden");
    let opened = opened_at(ComparedSide::Left, 20);

    // Act
    let is_same =
        [opened_at(ComparedSide::Right, 22), opened_at(ComparedSide::Left, 40), ComparisonSummary::default()].map(|other| opened.has_same_open(&other));

    // Assert
    assert_eq!(is_same, [true, false, false]);
}

proptest! {
    #[test]
    fn shown_place_when_given_any_two_texts_should_leave_out_what_is_hidden(left in texts(), right in texts()) {
        // Arrange
        let comparison = compare(&left, &right);

        // Act
        let summary = ComparisonSummary::default();

        // Assert
        check_places(&summary, &comparison)?;
    }

    #[test]
    fn shown_place_when_the_texts_were_edited_should_leave_out_what_is_hidden_now(left in texts(), right in texts(), left_edits in edits(), right_edits in edits()) {
        // Arrange
        let comparison = compare(&left, &right);
        let (left_buffer, right_buffer) = (edited(&left, &left_edits), edited(&right, &right_edits));

        // Act
        let mapped = comparison.mapped(ComparedSide::Right, &right_buffer).and_then(|mapped| mapped.mapped(ComparedSide::Left, &left_buffer));

        // Assert
        check_places(&ComparisonSummary::default(), &mapped.expect("both buffers know the version"))?;
    }

    #[test]
    fn opened_at_when_every_hidden_line_is_opened_should_show_all(left in texts(), right in texts(), right_edits in edits()) {
        // Arrange
        let comparison = compare(&left, &right).mapped(ComparedSide::Right, &edited(&right, &right_edits)).expect("the buffer knows the version");
        let mut summary = ComparisonSummary::default();

        // Act
        for line in (0..comparison.text(ComparedSide::Right).line_count()).rev() {
            summary = summary.opened_at(&comparison, ComparedSide::Right, LineIndex::new(line)).unwrap_or(summary);
        }

        // Assert
        for order in ORDERS {
            for place in 0..=hidden_places(&comparison, order).len() {
                prop_assert_eq!(summary.shown_place(&comparison, order, place), place);
                prop_assert_eq!(summary.place_shown(&comparison, order, place), place);
            }
        }
    }
}
