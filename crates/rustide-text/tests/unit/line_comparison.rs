//! Unit tests for [`LineComparison`]: two texts beside each other, line by line (FILECMD-043).

use std::ops::Range;

use proptest::prelude::*;

use crate::{ComparedRow, LineComparison, LineIndex, TextSnapshot, TextVersion};

/// Compares two texts.
fn compare(left: &str, right: &str) -> LineComparison {
    LineComparison::new(&TextSnapshot::new(left, TextVersion::default()), &TextSnapshot::new(right, TextVersion::default()))
}

/// Returns the rows as a person sees them: the line of each side, or `-` for a gap, with `=` between equal lines and `|` between others.
fn drawn(left: &str, right: &str) -> Vec<String> {
    let (left_lines, right_lines): (Vec<&str>, Vec<&str>) = (left.lines().collect(), right.lines().collect());
    let shown =
        |lines: &[&str], line: Option<LineIndex>| line.map_or_else(|| "-".to_owned(), |index| lines.get(index.get()).copied().unwrap_or_default().to_owned());
    let draw = |row: &ComparedRow| format!("{}{}{}", shown(&left_lines, row.left), if row.is_equal { '=' } else { '|' }, shown(&right_lines, row.right));
    compare(left, right).rows().iter().map(draw).collect()
}

/// Covers FILECMD-043: equal lines are beside each other, and where one side has no line there is a gap.
#[test]
fn rows_when_lines_differ_should_have_equal_lines_beside_each_other() {
    let cases: [(&str, &str, &str, &[&str]); 9] = [
        ("equal", "a\nb", "a\nb", &["a=a", "b=b"]),
        ("a line more", "a\nc", "a\nb\nc", &["a=a", "-|b", "c=c"]),
        ("a line less", "a\nb\nc", "a\nc", &["a=a", "b|-", "c=c"]),
        ("a changed line", "a\nb\nc", "a\nx\nc", &["a=a", "b|x", "c=c"]),
        ("one line became three", "a\nb\nc", "a\nx\ny\nz\nc", &["a=a", "b|x", "-|y", "-|z", "c=c"]),
        ("three lines became one", "a\nx\ny\nz\nc", "a\nb\nc", &["a=a", "x|b", "y|-", "z|-", "c=c"]),
        ("a line more at the start", "b", "a\nb", &["-|a", "b=b"]),
        ("a line more at the end", "a", "a\nb", &["a=a", "-|b"]),
        ("nothing in common", "a\nb", "x\ny", &["a|x", "b|y"]),
    ];
    for (case, left, right, expected) in cases {
        // Act
        let rows = drawn(left, right);

        // Assert
        assert_eq!(rows, expected, "{case}");
    }
}

/// Covers FILECMD-043: upper and lower case, and space at either end, make lines differ. The kind of line breaks does not: the headings say that.
#[test]
fn rows_when_lines_differ_in_little_should_go_by_their_text_alone() {
    let cases =
        [("A", "a", false), ("a", "a ", false), ("\ta", "    a", false), ("e\u{301}", "\u{e9}", false), ("a\r\nb\r\n", "a\nb\n", true), ("a\rb", "a\nb", true)];
    for (left, right, are_equal) in cases {
        // Act
        let comparison = compare(left, right);

        // Assert
        assert_eq!(comparison.rows().iter().all(|row| row.is_equal), are_equal, "{left:?}, {right:?}");
        assert_eq!(comparison.differences().is_empty(), are_equal, "{left:?}, {right:?}");
    }
}

/// Covers FILECMD-043: F8 goes from one run of lines that differ to the next one.
#[test]
#[expect(clippy::single_range_in_vec_init, reason = "a list with one run of rows is meant, not the numbers in it")]
fn differences_when_there_are_several_should_be_the_runs_between_equal_lines() {
    let cases: [(&str, &str, &str, &[Range<usize>]); 5] = [
        ("equal", "a\nb", "a\nb", &[]),
        ("changed and added lines together", "a\nb\nc", "a\nx\ny\nc", &[1..3]),
        ("two places", "a\nb\nc\nd\ne", "a\nx\nc\nd", &[1..2, 4..5]),
        ("all of it", "a\nb", "x", &[0..2]),
        ("the first and the last line", "a\nb\nc", "x\nb\ny", &[0..1, 2..3]),
    ];
    for (case, left, right, expected) in cases {
        // Act
        let comparison = compare(left, right);

        // Assert
        assert_eq!(comparison.differences(), expected, "{case}");
    }
}

/// Covers FILECMD-043: an empty text is one empty line, as everywhere in Rustide, and so is what follows a last line break.
#[test]
fn rows_when_a_text_is_empty_or_ends_with_a_line_break_should_count_the_last_line() {
    for (left, right, count) in [("", "", 1), ("a\n", "a\n", 2), ("a", "a\n", 2), ("", "a", 1), ("", "a\nb\n", 3)] {
        // Act
        let comparison = compare(left, right);

        // Assert
        assert_eq!(comparison.rows().len(), count, "{left:?}, {right:?}: {:?}", comparison.rows());
    }
}

/// Covers FILECMD-043 for large files: many lines without one in common, and few lines again and again, are compared too. A way that looks at each pair of
/// lines would not come to an end here.
#[test]
fn rows_when_the_texts_are_large_should_still_hold_every_line() {
    let count: usize = 60_000;
    let numbered = |mark: char| (0..count).flat_map(|line| [mark.to_string(), line.to_string(), "\n".to_owned()]).collect::<String>();
    let repeated = |every: usize| (0..count).map(|line| if line % every == 0 { "}\n" } else { "\n" }).collect::<String>();
    for (case, left, right) in [("nothing in common", numbered('a'), numbered('b')), ("few different lines", repeated(3), repeated(7))] {
        // Act
        let comparison = compare(&left, &right);

        // Assert
        let sides = comparison
            .rows()
            .iter()
            .fold((0, 0), |(on_the_left, on_the_right), row| (on_the_left + usize::from(row.left.is_some()), on_the_right + usize::from(row.right.is_some())));
        assert_eq!(sides, (count + 1, count + 1), "{case}");
    }
}

/// Lines of which many are equal, joined by line feeds.
fn texts() -> impl Strategy<Value = String> {
    prop::collection::vec(prop::sample::select(vec!["", "a", "b", "c", "}"]), 0..12).prop_map(|lines| lines.join("\n"))
}

/// Returns the most lines that two texts can have beside each other, found by trying all pairs.
fn most_equal(left: &[&str], right: &[&str]) -> usize {
    let mut best = vec![0_usize; right.len() + 1];
    for left_line in left {
        let mut diagonal = 0;
        for (index, right_line) in right.iter().enumerate() {
            let above = best.get(index + 1).copied().unwrap_or_default();
            let before = best.get(index).copied().unwrap_or_default();
            let found = if left_line == right_line { diagonal + 1 } else { above.max(before) };
            diagonal = above;
            if let Some(cell) = best.get_mut(index + 1) {
                *cell = found;
            }
        }
    }
    best.last().copied().unwrap_or_default()
}

proptest! {
    /// Covers FILECMD-043: whatever the texts are, each line of each side is there once and in order, what is called equal is equal, no row is empty, the runs
    /// are exactly the rows that differ, and in small texts as many equal lines as possible are beside each other.
    #[test]
    fn new_when_given_any_two_texts_should_lose_no_line(left in texts(), right in texts()) {
        // Act
        let comparison = compare(&left, &right);

        // Assert
        let (left_lines, right_lines): (Vec<&str>, Vec<&str>) = (left.split('\n').collect(), right.split('\n').collect());
        let rows = comparison.rows();
        let on_the_left: Vec<usize> = rows.iter().filter_map(|row| row.left).map(LineIndex::get).collect();
        let on_the_right: Vec<usize> = rows.iter().filter_map(|row| row.right).map(LineIndex::get).collect();
        prop_assert_eq!(on_the_left, (0..left_lines.len()).collect::<Vec<_>>());
        prop_assert_eq!(on_the_right, (0..right_lines.len()).collect::<Vec<_>>());
        for row in rows {
            prop_assert!(row.left.is_some() || row.right.is_some());
            let texts = (row.left.and_then(|line| left_lines.get(line.get())), row.right.and_then(|line| right_lines.get(line.get())));
            prop_assert_eq!(row.is_equal, texts.0 == texts.1, "{:?}", texts);
        }
        let differing: Vec<usize> = (0..rows.len()).filter(|index| rows.get(*index).is_some_and(|row| !row.is_equal)).collect();
        prop_assert_eq!(comparison.differences().iter().cloned().flatten().collect::<Vec<_>>(), differing);
        prop_assert!(comparison.differences().windows(2).all(|pair| matches!(pair, [first, second] if first.end < second.start)));
        prop_assert_eq!(rows.iter().filter(|row| row.is_equal).count(), most_equal(&left_lines, &right_lines));
    }
}
