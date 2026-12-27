//! Unit tests for [`IndexPart`].

use std::sync::atomic::AtomicBool;

use rustide_testkit::DeterministicRandom;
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

/// Covers COMPARE-083 and COMPARE-086: what does not fit is not guessed. The difference has the lines "}", "" and "}", and the last one is staged. The staged
/// "}" can be the first or the last one, and the empty line is put below it as if it were the first, so the two are staged in the wrong order without a word.
#[test]
fn text_with_lines_when_an_equal_line_of_the_difference_is_staged_should_not_mix_up_their_order() {
    // Arrange
    let (left, right) = ("old\nend\n", "}\n\n}\nend\n");
    let last = part(left, right, &added(2), ComparedSide::Left).text_with_lines(&snapshot(left)).expect("the last line has its place");

    // Act
    let both = part(left, right, &added(1), ComparedSide::Left).text_with_lines(&snapshot(&last));

    // Assert
    assert_eq!(last, "old\n}\nend\n");
    assert!(both.is_err() || both.as_deref() == Ok("old\n\n}\nend\n"), "{both:?}");
}
/// Returns a text of up to six lines, many of which are equal.
fn random_text(random: &mut DeterministicRandom) -> String {
    (0..random.usize_in(0..=6))
        .map(|_| {
            if random.usize_in(0..=2) == 0 {
                "a\n"
            } else if random.usize_in(0..=1) == 0 {
                "b\n"
            } else {
                "c\n"
            }
        })
        .collect()
}

/// Returns the lines of `text` in alphabetical order.
fn sorted_lines(text: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = text.lines().collect();
    lines.sort_unstable();
    lines
}

/// Covers COMPARE-083 and COMPARE-086: rows of differences that are taken one by one, in any order, each change nothing but their own lines, or are refused.
/// When all were taken, the text is the other one. It is not when equal lines are in a difference, whose neighbors are then put on the wrong side of them.
#[test]
fn text_with_lines_when_rows_are_taken_in_any_order_should_change_nothing_but_their_lines() {
    let mut random = DeterministicRandom::default();
    let mut complete_count = 0;
    for _ in 0..4_000 {
        // Arrange
        let (left, right) = (random_text(&mut random), random_text(&mut random));
        let into = if random.usize_in(0..=1) == 0 { ComparedSide::Left } else { ComparedSide::Right };
        let comparison =
            TextComparison::try_new(&snapshot(&left), &snapshot(&right), WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).expect("nobody stops it");
        let path = RepositoryPath::from_bytes(b"Program.cs".to_vec());
        let mut rows = Vec::new();
        for index in 0..comparison.difference_count() {
            let whole = comparison.difference(index).expect("the difference is there");
            let (removed, came) = (whole.left_lines.start.get()..whole.left_lines.end.get(), whole.right_lines.start.get()..whole.right_lines.end.get());
            let is_longer_left = removed.len() > came.len();
            for line in if is_longer_left { removed } else { came } {
                let only = LineIndex::new(line)..LineIndex::new(line + 1);
                let chosen = if is_longer_left { ChosenLines::Removed(only) } else { ChosenLines::Added(only) };
                let row = comparison.part_of_difference(index, &chosen).expect("the line is in the difference");
                rows.insert(random.usize_in(0..=rows.len()), (index, row));
            }
        }
        let [start, end] = if into == ComparedSide::Left { [&left, &right] } else { [&right, &left] };
        let (mut now, mut is_complete) = (start.clone(), true);

        for (index, row) in rows {
            // Act
            let taken = IndexPart::new((path.clone(), path.clone()), &comparison, (index, &row), into, EncodingDetection::default()).expect("the row is there");
            let Ok(text) = taken.text_with_lines(&snapshot(&now)) else {
                is_complete = false;
                continue;
            };

            // Assert
            let [goes, comes] = if into == ComparedSide::Left {
                [(&left, &row.left_lines), (&right, &row.right_lines)]
            } else {
                [(&right, &row.right_lines), (&left, &row.left_lines)]
            }
            .map(|(from, lines)| from.lines().skip(lines.start.get()).take(lines.end.get() - lines.start.get()).collect::<Vec<_>>());
            let mut expected = sorted_lines(&now);
            for line in &goes {
                let place = expected.iter().position(|known| known == line);
                assert!(place.is_some(), "{left:?} and {right:?}, {now:?} has no {line:?} to give");
                expected.remove(place.unwrap_or_default());
            }
            expected.extend(comes);
            expected.sort_unstable();
            assert_eq!(sorted_lines(&text), expected, "{left:?} and {right:?} into {into:?}: {row:?} of {now:?} gave {text:?}");
            now = text;
        }
        if is_complete {
            assert_eq!(&now, end, "{left:?} and {right:?} into {into:?}");
            complete_count += 1;
        }
    }
    assert!(complete_count > 2_000, "only {complete_count} texts were taken over whole");
}

/// Covers COMPARE-086: the difference has the lines "}", "" and "}", and one "}" is staged. Which one that is nobody can tell, so the empty line is refused,
/// also when something changed elsewhere. The whole difference still has its place, and so has a line that comes to stand alike either way.
#[test]
fn text_with_lines_when_an_equal_line_is_staged_should_refuse_only_what_is_not_certain() {
    let (left, right) = ("a\nend\n", "a\n}\n\n}\nend\n");
    let cases = [
        ("the empty line", added(2), "a\n}\nend\n", Err(PartProblem::Uncertain)),
        ("the empty line, changed elsewhere", added(2), "0\na\n}\nend\n", Err(PartProblem::Uncertain)),
        ("the other of the equal lines", added(3), "a\n}\nend\n", Ok("a\n}\n}\nend\n")),
        ("the whole difference", ChosenLines::All, "a\n}\nend\n", Ok(right)),
        ("the whole difference, all but one line", ChosenLines::All, "a\n}\n\nend\n", Ok(right)),
        ("the whole difference, all of it", ChosenLines::All, right, Err(PartProblem::Done)),
    ];
    for (case, chosen, now, expected) in cases {
        // Act
        let text = part(left, right, &chosen, ComparedSide::Left).text_with_lines(&snapshot(now));

        // Assert
        assert_eq!(text.as_deref(), expected.as_deref(), "case: {case}");
    }
}
