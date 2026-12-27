//! Unit tests for [`IndexPart`].

use std::sync::atomic::AtomicBool;

use rustide_text::{ChosenLines, ComparedSide, EncodingDetection, LineIndex, TextComparison, TextSnapshot, TextVersion, WhiteSpaceAtEnds};

use super::PartProblem;
use crate::{IndexPart, RepositoryPath};

/// Returns a snapshot of `text`.
fn snapshot(text: &str) -> TextSnapshot {
    TextSnapshot::new(text, TextVersion::default())
}

/// Returns the part of the only difference between `left` and `right` that has `chosen`, which goes into the text on `into`.
fn part(left: &str, right: &str, chosen: &ChosenLines, into: ComparedSide) -> IndexPart {
    let comparison =
        TextComparison::try_new(&snapshot(left), &snapshot(right), WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).expect("nobody stops the comparison");
    let lines = comparison.part_of_difference(0, chosen).expect("the lines are in the difference");
    let path = RepositoryPath::from_bytes(b"Program.cs".to_vec());
    IndexPart::new((path.clone(), path), &comparison, (0, &lines), into, EncodingDetection::default()).expect("the difference is there")
}

/// Returns the line with the number `line`, counted from 0, of the right text.
fn added(line: usize) -> ChosenLines {
    ChosenLines::Added(LineIndex::new(line)..LineIndex::new(line + 1))
}

/// Covers COMPARE-083 and COMPARE-086: lines find their place also when others of the same comparison were staged before, or something changed elsewhere.
#[test]
fn text_with_lines_when_the_index_has_changed_elsewhere_should_change_nothing_but_the_lines() {
    let (left, right) = ("a\nb\nend\n", "a\nX\nY\nZ\nend\n");
    let cases = [
        ("nothing changed", left, added(1), "a\nX\nend\n"),
        ("a line that comes without one going", left, added(3), "a\nb\nZ\nend\n"),
        ("lines above are there now", "0\na\nb\nend\n", added(1), "0\na\nX\nend\n"),
        ("other line breaks", "a\r\nb\r\nend\r\n", added(2), "a\r\nb\r\nY\r\nend\r\n"),
        ("the lines above it are staged", "a\nX\nY\nend\n", added(3), "a\nX\nY\nZ\nend\n"),
        ("the line below it is staged", "a\nX\nZ\nend\n", added(2), "a\nX\nY\nZ\nend\n"),
        ("the last line is staged and the first comes", "a\nb\nZ\nend\n", added(1), "a\nX\nZ\nend\n"),
    ];
    for (case, now, chosen, expected) in cases {
        // Act
        let text = part(left, right, &chosen, ComparedSide::Left).text_with_lines(&snapshot(now));

        // Assert
        assert_eq!(text.as_deref(), Ok(expected), "case: {case}");
    }
}

/// Covers COMPARE-081: an unstaged line is that of the last commit again.
#[test]
fn text_with_lines_when_lines_are_unstaged_should_put_those_of_the_commit_in_place() {
    let (left, right) = ("a\nb\nend\n", "a\nX\nY\nend\n");
    let cases =
        [("the whole difference", ChosenLines::All, left), ("one that came", added(2), "a\nX\nend\n"), ("one that differs", added(1), "a\nb\nY\nend\n")];
    for (case, chosen, expected) in cases {
        // Act
        let text = part(left, right, &chosen, ComparedSide::Right).text_with_lines(&snapshot(right));

        // Assert
        assert_eq!(text.as_deref(), Ok(expected), "case: {case}");
    }
}

/// Covers COMPARE-086: what does not fit is not guessed.
#[test]
fn text_with_lines_when_the_lines_have_no_place_should_say_why() {
    let cases = [
        ("the line has changed", "a\nb\nend\n", "a\nX\nend\n", "a\nother\nend\n", PartProblem::Changed),
        ("the line is gone", "a\nb\nend\n", "a\nX\nend\n", "a\nend\n", PartProblem::Changed),
        ("only its white space has changed", "a\nb\nend\n", "a\nX\nend\n", "a\nb \nend\n", PartProblem::Changed),
        ("other lines came there", "a\nend\n", "a\nX\nend\n", "a\nother\nend\n", PartProblem::Changed),
        ("a changed line is staged", "a\nb\nend\n", "a\nX\nend\n", "a\nX\nend\n", PartProblem::Done),
        ("an added line is staged", "a\nend\n", "a\nX\nend\n", "a\nX\nend\n", PartProblem::Done),
        ("a removed line is staged", "a\nb\nend\n", "a\nend\n", "a\nend\n", PartProblem::Done),
        ("a line to be removed has changed", "a\nb\nend\n", "a\nend\n", "a\nother\nend\n", PartProblem::Changed),
    ];
    for (case, left, right, now, expected) in cases {
        // Act
        let text = part(left, right, &ChosenLines::All, ComparedSide::Left).text_with_lines(&snapshot(now));

        // Assert
        assert_eq!(text, Err(expected), "case: {case}");
    }
}
