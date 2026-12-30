//! Unit tests for [`IndexPart`].

use std::{collections::BTreeSet, path::Path, sync::atomic::AtomicBool};

use rustide_testkit::DeterministicRandom;
use rustide_text::{ChosenLines, ComparedSide, EncodingDetection, LineIndex, TextComparison, TextSnapshot, TextVersion, WhiteSpaceAtEnds};

use super::PartProblem;
use crate::{IndexPart, RepositoryPath, taken_parts::TakenParts};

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

/// Covers GITLINK-046: lines of several differences are put in place together. Those that are there already are passed over, unless all are, and when one has
/// no place, none is.
#[test]
fn text_with_all_lines_when_the_part_has_several_differences_should_put_all_or_none_in_place() {
    // Arrange
    let (left, right) = ("a\nb\nc\nd\ne\nf\n", "a\nB\nc\nd\nD\ne\n");
    let comparison =
        TextComparison::try_new(&snapshot(left), &snapshot(right), WhiteSpaceAtEnds::Counted, &AtomicBool::new(false)).expect("nobody stops the comparison");
    let path = RepositoryPath::from_bytes(b"Program.cs".to_vec());
    let part_of = |index: usize| {
        let whole = comparison.difference(index)?;
        IndexPart::new((path.clone(), path.clone()), &comparison, (index, &whole), ComparedSide::Left, EncodingDetection::default())
    };
    let joined = IndexPart::joined((0..comparison.difference_count()).filter_map(part_of)).expect("there are differences");
    let cases = [
        ("nothing is staged", left, Ok(right)),
        ("the first is staged", "a\nB\nc\nd\ne\nf\n", Ok(right)),
        ("a line above is staged since", "0\na\nb\nc\nd\ne\nf\n", Ok("0\na\nB\nc\nd\nD\ne\n")),
        ("all are staged", right, Err(PartProblem::Done)),
        ("one is another line now", "a\nother\nc\nd\ne\nf\n", Err(PartProblem::Changed)),
    ];

    for (case, now, expected) in cases {
        // Act
        let text = joined.text_with_all_lines(None, &snapshot(now));

        // Assert
        assert_eq!(text.as_deref().map_err(|problem| *problem), expected, "case: {case}");
    }
    assert_eq!(joined.further.len(), 2);
    assert_eq!(IndexPart::joined([]), None);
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

/// How many different rows a comparison of [`Walk`] has at most, so that every choice of them can be looked at.
const MOST_ROWS: usize = 9;

/// A row of a comparison: its line before it is taken over, the one after that, and the number of its difference.
type Row = (Option<String>, Option<String>, Option<usize>);

/// A comparison as rows, of which some are taken over.
struct Walk {
    /// The comparison.
    comparison: TextComparison,
    /// The text that lines come into.
    into: ComparedSide,
    /// Each row: the line before it is taken over, the one after that, and the number of its difference.
    rows: Vec<Row>,
}

impl Walk {
    /// Compares `left` and `right`.
    fn new(left: &str, right: &str, into: ComparedSide, white_space: WhiteSpaceAtEnds) -> Self {
        let comparison = TextComparison::try_new(&snapshot(left), &snapshot(right), white_space, &AtomicBool::new(false)).expect("nobody stops the comparison");
        let lines = |side: ComparedSide| -> Vec<String> { comparison.text(side).to_text().split('\n').map(str::to_owned).collect() };
        let (seen, source) = (lines(into), lines(into.other()));
        let (mut rows, mut next) = (Vec::new(), 0);
        for index in 0..comparison.difference_count() {
            let whole = comparison.difference(index).expect("the difference is there");
            let (goes, comes) = if into == ComparedSide::Left { (whole.left_lines, whole.right_lines) } else { (whole.right_lines, whole.left_lines) };
            rows.extend(seen[next..goes.start.get()].iter().map(|line| (Some(line.clone()), Some(line.clone()), None)));
            let (gone, come) = (&seen[goes.start.get()..goes.end.get()], &source[comes.start.get()..comes.end.get()]);
            rows.extend((0..gone.len().max(come.len())).map(|row| (gone.get(row).cloned(), come.get(row).cloned(), Some(index))));
            next = goes.end.get();
        }
        rows.extend(seen[next..].iter().map(|line| (Some(line.clone()), Some(line.clone()), None)));
        Self { comparison, into, rows }
    }

    /// Returns the numbers of the rows that differ.
    fn different_rows(&self) -> Vec<usize> {
        (0..self.rows.len()).filter(|row| self.rows[*row].2.is_some()).collect()
    }

    /// Returns the text in which the rows `taken` are taken over.
    fn text_with(&self, taken: &[usize]) -> String {
        let line = |(number, (seen, source, _)): (usize, &Row)| {
            if taken.contains(&number) { source.clone() } else { seen.clone() }
        };
        self.rows.iter().enumerate().filter_map(line).collect::<Vec<_>>().join("\n")
    }

    /// Returns the part with the rows from `first` to `last`, which are of one difference.
    fn part(&self, first: usize, last: usize) -> IndexPart {
        let index = self.rows[first].2.expect("the row differs");
        let start = self.rows.iter().position(|row| row.2 == Some(index)).expect("the row is there");
        let whole = self.comparison.difference(index).expect("the difference is there");
        let (left, right) = (whole.left_lines, whole.right_lines);
        let is_longer_left = left.end.get() - left.start.get() > right.end.get() - right.start.get();
        let top = if is_longer_left { left.start.get() } else { right.start.get() };
        let lines = LineIndex::new(top + first - start)..LineIndex::new(top + last + 1 - start);
        let chosen = if is_longer_left { ChosenLines::Removed(lines) } else { ChosenLines::Added(lines) };
        let part = self.comparison.part_of_difference(index, &chosen).expect("the rows are in the difference");
        let path = RepositoryPath::from_bytes(b"Program.cs".to_vec());
        IndexPart::new((path.clone(), path), &self.comparison, (index, &part), self.into, EncodingDetection::default()).expect("the difference is there")
    }

    /// Returns some rows of one difference: the first and the last one.
    fn random_rows(&self, random: &mut DeterministicRandom) -> Option<(usize, usize)> {
        let different = self.different_rows();
        let first = *different.get(random.usize_in(0..=different.len().checked_sub(1)?))?;
        let end = (first..self.rows.len()).take_while(|row| self.rows[*row].2 == self.rows[first].2).last()?;
        Some((first, if random.usize_in(0..=2) == 0 { random.usize_in(first..=end) } else { first }))
    }

    /// Returns every text that the rows from `first` to `last` can lead to when `now` is there and nobody knows which rows were taken over: one for each choice
    /// of rows that gives `now` and has not all of them.
    fn possible_texts(&self, now: &str, (first, last): (usize, usize)) -> BTreeSet<String> {
        let different = self.different_rows();
        let mut texts = BTreeSet::new();
        for choice in 0..1_usize << different.len() {
            let mut taken: Vec<usize> = different.iter().enumerate().filter(|(place, _)| choice >> place & 1 == 1).map(|(_, row)| *row).collect();
            if (first..=last).all(|row| taken.contains(&row)) || self.text_with(&taken) != now {
                continue;
            }
            taken.extend(first..=last);
            texts.insert(self.text_with(&taken));
        }
        texts
    }
}

/// Returns a text of up to eight lines, one of `lines` each, that ends with a line break or without one.
fn text_of(lines: &[&str], random: &mut DeterministicRandom) -> String {
    let count = random.usize_in(0..=8);
    (0..count).map(|_| lines[random.usize_in(0..=lines.len() - 1)]).collect::<Vec<_>>().join("\n")
}

/// Covers COMPARE-083 and COMPARE-086: without a note of what was taken before, as after a restart, rows come to the only place that fits what is there, and
/// are refused when there are several.
#[test]
fn text_with_lines_when_some_rows_are_there_should_find_the_only_place_or_refuse() {
    // Arrange
    let mut random = DeterministicRandom::default();
    let (mut wrong, mut needless, mut counts) = (Vec::new(), Vec::new(), [0_usize; 3]);
    for _ in 0..6_000 {
        let kinds: &[&str] = if random.usize_in(0..=1) == 0 { &["a", "b"] } else { &["", "}", "x", "y", "z"] };
        let (left, right) = (text_of(kinds, &mut random), text_of(kinds, &mut random));
        let into = if random.usize_in(0..=1) == 0 { ComparedSide::Left } else { ComparedSide::Right };
        let walk = Walk::new(&left, &right, into, WhiteSpaceAtEnds::Counted);
        let different = walk.different_rows();
        let Some(rows) = walk.random_rows(&mut random).filter(|_| different.len() <= MOST_ROWS) else { continue };
        let taken: Vec<usize> = different.into_iter().filter(|_| random.usize_in(0..=1) == 0).collect();
        let now = walk.text_with(&taken);
        let possible = walk.possible_texts(&now, rows);

        // Act
        let text = walk.part(rows.0, rows.1).text_with_lines(&snapshot(&now));

        // Assert
        let case = format!("{left:?} and {right:?} into {into:?}: rows {rows:?} into {now:?} gave {text:?}, possible are {possible:?}");
        match (&text, possible.len()) {
            (Ok(found), 1) if possible.contains(found) => counts[0] += 1,
            (Ok(_), _) => wrong.push(case),
            (Err(PartProblem::Done), 0) => counts[1] += 1,
            (Err(PartProblem::Uncertain), 2..) => counts[2] += 1,
            (Err(_), _) => needless.push(case),
        }
    }
    assert!(counts.iter().all(|count| *count > 100), "every outcome has to come often enough: {counts:?}");
    assert!(needless.is_empty(), "{} are refused for nothing, such as {:#?}", needless.len(), &needless[..needless.len().min(12)]);
    assert!(wrong.is_empty(), "{} are wrong, such as {:#?}", wrong.len(), &wrong[..wrong.len().min(12)]);
}

/// Covers COMPARE-086: with the note of what was taken before, rows that are taken one after the other in any order always have their place, also among equal
/// ones.
#[test]
fn text_with_lines_after_when_all_before_is_noted_should_never_refuse_or_err() {
    let mut random = DeterministicRandom::default();
    let kinds = ["", "}", "x", "}", "", "y"];
    for _ in 0..4_000 {
        // Arrange
        let (left, right) = (text_of(&kinds, &mut random), text_of(&kinds, &mut random));
        let into = if random.usize_in(0..=1) == 0 { ComparedSide::Left } else { ComparedSide::Right };
        let walk = Walk::new(&left, &right, into, WhiteSpaceAtEnds::Counted);
        let (mut taken, mut now, folder) = (Vec::new(), walk.text_with(&[]), Path::new("repository"));
        let mut note: Option<TakenParts> = None;
        for _ in 0..12 {
            let Some(rows) = walk.random_rows(&mut random) else { break };
            if (rows.0..=rows.1).any(|row| taken.contains(&row)) {
                continue;
            }
            let part = walk.part(rows.0, rows.1);
            let before = note.as_ref().and_then(|known| known.before(folder, &part, &now)).unwrap_or_default().to_vec();

            // Act
            let text = part.text_with_lines_after(&before, &snapshot(&now));

            // Assert
            taken.extend(rows.0..=rows.1);
            assert_eq!(text, Ok(walk.text_with(&taken)), "{left:?} and {right:?} into {into:?}: rows {rows:?} into {now:?} after {before:?}");
            now = text.unwrap_or_default();
            note = TakenParts::new(folder, &part, before, now.clone());
        }
    }
}

/// Covers COMPARE-083 and COMPARE-086: what does not fit is not guessed. A line of the staged version that does not differ has changed right above or below the
/// row, and equal lines are around. The row is then put in the place of another line that is equal to the one it replaces, without a word.
#[test]
fn text_with_lines_when_a_line_beside_the_row_has_changed_should_not_take_an_equal_one() {
    // Arrange
    let line = |text: &str| Some(text.to_owned());
    let cases = [
        ("an empty line", ("\ncount++;\n", "{\ncount++;\ncount++;\n}"), (1, "count++;"), (2, "", "count++;"), "\n\n\n}", "\n\ncount++;\n}"),
        ("a brace", ("y\n}", "}\n}\ny\nz\nz"), (2, "y"), (3, "}", "z"), "}\n}\nz", "}\nz\nz"),
    ];
    for (case, (left, right), (beside, changed), (row, goes, comes), now, expected) in cases {
        let walk = Walk::new(left, right, ComparedSide::Left, WhiteSpaceAtEnds::Counted);
        assert_eq!(walk.rows[beside], (line(changed), line(changed), None), "case: {case}: the line beside the row does not differ");
        assert_eq!((&walk.rows[row].0, &walk.rows[row].1), (&line(goes), &line(comes)), "case: {case}: the row is the one that is meant");

        // Act
        let text = walk.part(row, row).text_with_lines(&snapshot(now));

        // Assert
        assert!(text.is_err() || text.as_deref() == Ok(expected), "case: {case}: {text:?}");
    }
}

/// Covers COMPARE-004 and COMPARE-086: when every row was staged and white space at the ends of lines is ignored since, the comparison can show an added line
/// at another place than before. The staged version is the whole file already, so nothing more comes into it.
#[test]
fn text_with_lines_after_when_all_is_there_and_white_space_is_ignored_since_should_take_nothing() {
    // Arrange
    let mut random = DeterministicRandom::default();
    let kinds = ["", "  ", "x", "}", "y"];
    let folder = Path::new("repository");
    let mut wrong = Vec::new();
    for _ in 0..6_000 {
        let (left, right) = (text_of(&kinds, &mut random), text_of(&kinds, &mut random));
        let into = if random.usize_in(0..=1) == 0 { ComparedSide::Left } else { ComparedSide::Right };
        let [first, second] = [WhiteSpaceAtEnds::Counted, WhiteSpaceAtEnds::Ignored].map(|white_space| Walk::new(&left, &right, into, white_space));
        let whole = first.text_with(&first.different_rows());
        let note = first.different_rows().into_iter().fold(None, |note: Option<TakenParts>, row| {
            let part = first.part(row, row);
            let before = note.as_ref().and_then(|known| known.before(folder, &part, &whole)).unwrap_or_default().to_vec();
            TakenParts::new(folder, &part, before, whole.clone())
        });
        let (Some(note), Some(rows)) = (note, second.random_rows(&mut random)) else { continue };
        let known = first.part(first.different_rows()[0], first.different_rows()[0]);
        let part = IndexPart { seen: known.seen, source: known.source, ..second.part(rows.0, rows.1) };
        let before = note.before(folder, &part, &whole).expect("the texts are the same");

        // Act
        let text = part.text_with_lines_after(before, &snapshot(&whole));

        // Assert
        if text.as_ref().is_ok_and(|found| *found != whole) {
            wrong.push(format!("{:02} {left:?} and {right:?} into {into:?}, rows {rows:?}: {text:?}", left.len() + right.len()));
        }
    }
    wrong.sort();
    assert!(wrong.is_empty(), "{} are wrong, such as {:#?}", wrong.len(), &wrong[..wrong.len().min(12)]);
}

/// Covers COMPARE-004 and COMPARE-086: a line whose white space was staged before is not shown as a difference any more, and the others keep their place.
#[test]
fn text_with_lines_when_hidden_white_space_is_staged_should_find_the_place() {
    // Arrange
    let walk = Walk::new("a\nb\nend", "  a\nc\nend", ComparedSide::Left, WhiteSpaceAtEnds::Ignored);

    // Act
    let text = walk.part(1, 1).text_with_lines(&snapshot("  a\nb\nend"));

    // Assert
    assert_eq!(text.as_deref(), Ok("  a\nc\nend"));
}

/// Covers COMPARE-083 and COMPARE-086: all added lines above "{" are staged, and another program has changed the line below it. One of the equal "}" can be the
/// line that was there before, so "{" is not put above lines that come before it in the file.
#[test]
fn text_with_lines_when_a_line_below_an_added_one_has_changed_should_not_put_it_above_its_neighbors() {
    // Arrange
    let walk = Walk::new("}", "y\n}\n}\n{\n}", ComparedSide::Left, WhiteSpaceAtEnds::Counted);

    // Act
    let text = walk.part(3, 3).text_with_lines(&snapshot("y\n}\n}\nother"));

    // Assert
    assert!(text.is_err() || text.as_deref() == Ok("y\n}\n}\n{\nother"), "{text:?}");
}
