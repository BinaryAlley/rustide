//! Unit tests for [`edit_with_lines_of`].

use std::{ops::Range, sync::atomic::AtomicBool};

use proptest::prelude::*;

use crate::{ChosenLines, LineIndex, TextBuffer, TextComparison, TextSnapshot, WhiteSpaceAtEnds, edit_with_lines_of};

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
        ("mixed line breaks of other lines stay", "a\r\nb\nc\rd\n", 1..2, "a\nX\nc\nd\n", 1..2, "a\r\nX\r\nc\rd\n"),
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

proptest! {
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
