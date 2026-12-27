//! Unit tests for [`ChosenLines`].

use std::{ops::Range, sync::atomic::AtomicBool};

use crate::{ChosenLines, LineIndex, TextComparison, TextSnapshot, TextVersion, WhiteSpaceAtEnds};

/// Compares two texts to the end.
fn compare(left: &str, right: &str) -> TextComparison {
    let [left, right] = [left, right].map(|text| TextSnapshot::new(text, TextVersion::default()));
    TextComparison::try_new(&left, &right, WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).expect("nobody stops the comparison")
}

/// Returns the lines with these numbers.
fn lines(numbers: Range<usize>) -> Range<LineIndex> {
    LineIndex::new(numbers.start)..LineIndex::new(numbers.end)
}

/// Covers COMPARE-083: with a line goes the one that stands beside it, and one beside a filler row goes by itself.
#[test]
fn part_of_difference_when_lines_are_chosen_should_take_whole_rows() {
    let more_added = compare("same\na\nb\nend", "same\nx\ny\nz\nend");
    let more_removed = compare("same\na\nb\nc\nend", "same\nx\nend");
    let cases = [
        ("the whole difference", &more_added, ChosenLines::All, 1..3, 1..4),
        ("an added line with the removed one beside it", &more_added, ChosenLines::Added(lines(2..3)), 2..3, 2..3),
        ("an added line beside a filler row", &more_added, ChosenLines::Added(lines(3..4)), 3..3, 3..4),
        ("lines of both kinds", &more_added, ChosenLines::Added(lines(2..4)), 2..3, 2..4),
        ("a removed line with the added one beside it", &more_added, ChosenLines::Removed(lines(1..2)), 1..2, 1..2),
        ("a removed line beside a filler row", &more_removed, ChosenLines::Removed(lines(2..3)), 2..3, 2..2),
    ];
    for (case, comparison, chosen, left, right) in cases {
        // Act
        let part = comparison.part_of_difference(0, &chosen);

        // Assert
        let found = part.map(|difference| (difference.left_lines, difference.right_lines));
        assert_eq!(found, Some((lines(left), lines(right))), "case: {case}");
    }
}

/// Covers COMPARE-103: lines that are not in the difference are not taken for others.
#[test]
fn part_of_difference_when_lines_are_not_in_it_should_return_none() {
    let comparison = compare("same\na\nend", "same\nx\ny\nend");
    let cases = [
        ("no such difference", 1, ChosenLines::All),
        ("no line", 0, ChosenLines::Added(lines(1..1))),
        ("the line above too", 0, ChosenLines::Added(lines(0..2))),
        ("the line below too", 0, ChosenLines::Added(lines(1..4))),
        ("past the text", 0, ChosenLines::Removed(lines(usize::MAX - 1..usize::MAX))),
        ("the wrong way round", 0, ChosenLines::Removed(LineIndex::new(2)..LineIndex::new(1))),
    ];
    for (case, index, chosen) in cases {
        // Act
        let part = comparison.part_of_difference(index, &chosen);

        // Assert
        assert_eq!(part, None, "case: {case}");
    }
}
