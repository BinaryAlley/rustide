//! Unit tests for [`edit_with_lines_of`], [`edits_with_lines_of`] and [`edits_with_parts_of`].

use std::{ops::Range, sync::atomic::AtomicBool};

use proptest::{collection, prelude::*};

use crate::{ChosenLines, LineIndex, TextBuffer, TextComparison, TextSnapshot, WhiteSpaceAtEnds, edit_with_lines_of, edits_with_lines_of, edits_with_parts_of};

/// Returns the lines with these numbers.
fn lines(numbers: Range<usize>) -> Range<LineIndex> {
    LineIndex::new(numbers.start)..LineIndex::new(numbers.end)
}

/// Returns a snapshot of `text`.
fn snapshot(text: &str) -> TextSnapshot {
    TextBuffer::new(text).snapshot()
}

/// Returns `text` after `replaced` of its lines gave way to `taken` of `source`.
fn with_lines(text: &str, replaced: Range<usize>, source: &str, taken: Range<usize>) -> String {
    let mut buffer = TextBuffer::new(text);
    let edit = edit_with_lines_of(&buffer.snapshot(), lines(replaced), &snapshot(source), lines(taken));
    buffer.apply(&[edit]).expect("the edit is in the text").to_text()
}

/// Covers COMPARE-083 and COMPARE-086: nothing but the lines changes, and they come with the line breaks of the text.
#[test]
fn edit_with_lines_of_when_lines_are_replaced_should_change_nothing_else() {
    let cases = [
        ("a changed line", "a\nb\nc\n", 1..2, "a\nX\nc\n", 1..2, "a\nX\nc\n"),
        ("an added line", "a\nc\n", 1..1, "a\nb\nc\n", 1..2, "a\nb\nc\n"),
        ("a removed line", "a\nb\nc\n", 1..2, "a\nc\n", 1..1, "a\nc\n"),
        ("Windows line breaks stay", "a\r\nb\r\nc\r\n", 1..2, "a\nX\nY\nc\n", 1..3, "a\r\nX\r\nY\r\nc\r\n"),
        ("Unix line breaks stay", "a\nb\nc", 1..2, "a\r\nX\r\nc", 1..2, "a\nX\nc"),
        ("mixed line breaks of other lines stay", "a\r\nb\nc\rd\n", 1..2, "a\nX\nc\nd\n", 1..2, "a\r\nX\nc\rd\n"),
        ("a text of one line takes the breaks of the other", "a", 1..1, "a\r\nb\r\nc", 1..3, "a\r\nb\r\nc"),
        ("the last line without a line break", "a\nb", 1..2, "a\nX", 1..2, "a\nX"),
        ("a line break at the end comes", "a\nb", 2..2, "a\nb\n", 2..3, "a\nb\n"),
        ("a line break at the end goes", "a\nb\n", 2..3, "a\nb", 2..2, "a\nb"),
        ("a line after a last one without a line break", "a", 1..1, "a\nb\n", 1..2, "a\nb"),
        ("all lines go", "a\nb", 0..2, "", 0..0, ""),
        ("an empty text gets lines", "", 0..0, "a\nb\n", 0..2, "a\nb\n"),
        ("an empty text gets a line without a line break", "", 0..1, "a", 0..1, "a"),
        ("one line of an added file", "", 0..0, "a\nb\nc\n", 1..2, "b\n"),
        ("characters of several bytes", "Ã©\nðŸ˜€\nz", 1..2, "Ã©\næ¼¢\nz", 1..2, "Ã©\næ¼¢\nz"),
        ("lines past the end count as the end", "a", 7..9, "a\nb", 1..99, "a\nb"),
    ];
    for (case, text, replaced, source, taken, expected) in cases {
        // Act
        let result = with_lines(text, replaced, source, taken);

        // Assert
        assert_eq!(result, expected, "case: {case}");
    }
}

/// Returns the lines of `text` without their line breaks.
fn lines_of(text: &TextSnapshot) -> Vec<String> {
    (0..text.line_count()).map_while(|line| text.line_text(LineIndex::new(line))).map(String::from).collect()
}

/// Covers COMPARE-086: a line that comes keeps its line break, unless each text has a single kind, and two line breaks never become one.
#[test]
fn edit_with_lines_of_when_the_line_breaks_are_mixed_should_keep_that_of_each_line() {
    let cases = [
        ("the line of a text with one kind comes into one with several", "a\r\nb\nc", 1..2, "a\nX\nc", 1..2, "a\r\nX\nc"),
        ("the line of a text with several kinds comes into one with one", "a\nb\nc", 1..2, "a\nX\r\nc", 1..2, "a\nX\r\nc"),
        ("several lines with several kinds", "a\nc\n", 1..1, "a\nX\rY\r\nZ\nc\n", 1..4, "a\nX\rY\r\nZ\nc\n"),
        ("the last line of the source gets the line break that was there", "a\nb\r\nc", 1..2, "a\nX", 1..2, "a\nX\r\nc"),
        ("a line that ends with a return comes before an empty one", "a\nb\n\nc", 1..2, "a\nX\rc\r\n", 1..2, "a\nX\r\n\nc"),
        ("an empty line comes after one that ends with a return", "a\rb\nc", 1..2, "a\n\nc\r", 1..2, "a\r\r\nc"),
        ("the line between a return and an empty line goes", "a\rb\n\nc", 1..2, "a\r\nc\n", 1..1, "a\r\n\nc"),
        ("a line comes at the end", "a\r\nb", 2..2, "a\r\nb\nX", 2..3, "a\r\nb\nX"),
        ("the last line changes and the one above it keeps its end", "a\r\nb\nc", 2..3, "a\nb\rX", 2..3, "a\r\nb\nX"),
    ];
    for (case, text, replaced, source, taken, expected) in cases {
        // Act
        let result = with_lines(text, replaced, source, taken);

        // Assert
        assert_eq!(result, expected, "case: {case}");
    }
}

/// Covers COMPARE-086: with the last difference the line breaks of all other lines become those of the source, and before that none changes.
#[test]
fn edits_with_lines_of_when_nothing_differs_afterwards_should_give_the_source() {
    let cases = [
        ("the last difference", "a\r\nb\r\n\r\nc\r\n", 1..2, "a\nX\n\nc\n", 1..2, "a\nX\n\nc\n"),
        ("another line still differs", "a\r\nb\r\nc\r\n", 1..2, "a\nX\nZ\n", 1..2, "a\r\nX\r\nc\r\n"),
        ("another number of lines", "a\r\nb\r\nc\r\n", 1..2, "a\nX\nc\nd\n", 1..2, "a\r\nX\r\nc\r\n"),
        ("the lines above are others", "Z\r\nb\r\nc\r\n", 1..2, "a\nX\nc\n", 1..2, "Z\r\nX\r\nc\r\n"),
        ("a last line comes", "a\r\nb", 2..2, "a\nb\nX", 2..3, "a\nb\nX"),
        ("everything goes", "a\r\nb", 0..2, "", 0..1, ""),
    ];
    for (case, text, replaced, source, taken, expected) in cases {
        // Arrange
        let mut buffer = TextBuffer::new(text);

        // Act
        let edits = edits_with_lines_of(&buffer.snapshot(), lines(replaced), &snapshot(source), lines(taken));

        // Assert
        let result = buffer.apply(&edits).expect("the edits are in the text").to_text();
        assert_eq!(result, expected, "case: {case}");
    }
}

/// Covers GITLINK-046 and COMPARE-086: several parts are taken at once. When nothing differs afterwards the text is the source to the byte, and otherwise only
/// the parts change.
#[test]
fn edits_with_parts_of_when_several_parts_are_taken_should_change_all_of_them() {
    let source = "a\nX\nb\nY\nZ\nc\n";
    let cases = [
        ("all differences", "a\r\nb\r\nold\r\nc\r\n", vec![(1..1, 1..2), (2..3, 3..5)], source),
        ("another line still differs", "a\r\nb\r\nold\r\nd\r\n", vec![(1..1, 1..2), (2..3, 3..5)], "a\r\nX\r\nb\r\nY\r\nZ\r\nd\r\n"),
        ("one of two", "a\r\nb\r\nold\r\nc\r\n", vec![(1..1, 1..2)], "a\r\nX\r\nb\r\nold\r\nc\r\n"),
        ("none", "a\r\nb\r\n", Vec::new(), "a\r\nb\r\n"),
    ];
    for (case, text, parts, expected) in cases {
        // Arrange
        let mut buffer = TextBuffer::new(text);
        let parts: Vec<_> = parts.into_iter().map(|(replaced, taken)| (lines(replaced), lines(taken))).collect();

        // Act
        let edits = edits_with_parts_of(&buffer.snapshot(), &snapshot(source), &parts);

        // Assert
        let result = buffer.apply(&edits).expect("the edits are in the text").to_text();
        assert_eq!(result, expected, "case: {case}");
    }
}

proptest! {
    #[test]
    fn edits_with_lines_of_when_the_differences_are_taken_in_any_order_should_end_with_the_source(
        left in "[ab\r\n]{0,24}", right in "[abc\r\n]{0,24}", order in collection::vec(0..=1_000_usize, 32),
    ) {
        // Arrange
        let (mut buffer, source) = (TextBuffer::new(&left), snapshot(&right));
        let compare = |text: &TextSnapshot| {
            TextComparison::try_new(text, &source, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).expect("nobody stops the comparison")
        };
        let mut comparison = compare(&buffer.snapshot());
        let has_differences = comparison.difference_count() > 0;

        for choice in order {
            let Some(index) = choice.checked_rem(comparison.difference_count()) else { break };
            let part = comparison.part_of_difference(index, &ChosenLines::All).expect("the difference is there");
            let before = buffer.snapshot();
            let mut expected = lines_of(&before);
            expected.splice(part.left_lines.start.get()..part.left_lines.end.get(), lines_of(&source)[part.right_lines.start.get()..part.right_lines.end.get()].to_vec());

            // Act
            let edits = edits_with_lines_of(&before, part.left_lines, &source, part.right_lines);

            // Assert
            let after = buffer.apply(&edits).expect("the edits are in the text");
            prop_assert_eq!(lines_of(&after), if expected.is_empty() { vec![String::new()] } else { expected });
            comparison = compare(&after);
        }
        prop_assert_eq!(comparison.difference_count(), 0);
        prop_assert!(!has_differences || buffer.snapshot().is_same_text(&source), "{:?}", buffer.snapshot().to_text());
    }

    #[test]
    fn edit_with_lines_of_when_every_difference_is_taken_should_make_the_texts_equal(left in "[ab\n]{0,24}", right in "[abc\n]{0,24}") {
        // Arrange
        let (mut buffer, source) = (TextBuffer::new(&left), snapshot(&right));
        let comparison = TextComparison::try_new(&buffer.snapshot(), &source, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false))
            .expect("nobody stops the comparison");

        // Act
        for index in (0..comparison.difference_count()).rev() {
            let part = comparison.part_of_difference(index, &ChosenLines::All).expect("the difference is there");
            let edit = edit_with_lines_of(&buffer.snapshot(), part.left_lines, &source, part.right_lines);
            buffer.apply(&[edit]).expect("the edit is in the text");
        }

        // Assert
        prop_assert_eq!(buffer.snapshot().to_text(), right);
    }
}
