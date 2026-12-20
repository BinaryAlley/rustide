//! Integration tests for the line changes behind the change marks (GITLINK-031, EDITOR-133).

use std::{fmt::Write as _, ops::Range};

use rustide_text::{ByteOffset, TextSnapshot, TextVersion};
use rustide_user_interface::{ChangeMarkKind, LineChange, line_changes};

/// Returns the bytes of the lines of `text` that `lines` names, counted from 0, as a range.
fn line_range(text: &str, lines: Range<usize>) -> Range<usize> {
    let start: usize = text.split_inclusive('\n').take(lines.start).map(str::len).sum();
    let end: usize = text.split_inclusive('\n').take(lines.end).map(str::len).sum();
    start..end
}

/// One comparison of two texts: what the test calls it, the left text, the right text, and the changes expected, each as a kind and the lines of the
/// right text that it covers.
type LineCase<'text> = (&'text str, &'text str, &'text str, &'text [(&'text str, usize, usize)]);

/// Compares `left` with `right`.
fn changes(left: &str, right: &str) -> Vec<LineChange> {
    line_changes(&TextSnapshot::new(left, TextVersion::default()), &TextSnapshot::new(right, TextVersion::default()))
}

/// Returns the kind of `change` as the table names it.
fn kind_of(change: &LineChange) -> &'static str {
    match change.kind {
        ChangeMarkKind::Added => "added",
        ChangeMarkKind::Changed => "changed",
        ChangeMarkKind::Deleted => "deleted",
    }
}

/// Covers GITLINK-031 and EDITOR-133: line breaks do not count, empty texts, texts without a trailing newline, multi-byte letters and deleted lines
/// beside changed ones produce the whole-line byte ranges of the right text.
#[test]
fn line_changes_when_texts_have_unusual_lines_should_return_whole_byte_ranges_of_the_right_text() {
    // Arrange
    let cases: [LineCase<'_>; 9] = [
        ("CRLF against LF", "a\r\nb\r\n", "a\nb\n", &[]),
        ("empty against one line", "", "a\n", &[("added", 0, 1)]),
        ("one line against empty", "a\n", "", &[("deleted", 0, 0)]),
        ("last line changed without a trailing newline", "a\nb", "a\nc", &[("changed", 1, 2)]),
        ("line added at the end without a trailing newline", "a\nb", "a\nb\nc", &[("added", 2, 3)]),
        ("last line deleted without a trailing newline", "a\nb", "a", &[("deleted", 1, 1)]),
        ("multi-byte letters", "é\nb\n", "é\nβ\n", &[("changed", 1, 2)]),
        ("deleted lines beside a changed line", "a\nb\nc\nd", "a\nx\nd", &[("changed", 1, 2)]),
        ("a byte-order mark", "\u{feff}a\n", "a\n", &[("changed", 0, 1)]),
    ];
    for (case, left, right, expected) in cases {
        // Act
        let found = changes(left, right);

        // Assert
        let found: Vec<(&str, usize, usize)> = found.iter().map(|change| (kind_of(change), change.range.start.get(), change.range.end.get())).collect();
        let expected: Vec<(&str, usize, usize)> = expected
            .iter()
            .map(|(kind, lines_start, lines_end)| (*kind, line_range(right, *lines_start..*lines_end).start, line_range(right, *lines_start..*lines_end).end))
            .collect();
        assert_eq!(found, expected, "{case}");
    }
}

/// Covers GITLINK-031: NUL characters are ordinary line text and as many changed lines as the text holds are reported in order, each in its own line.
#[test]
fn line_changes_when_many_lines_change_should_return_each_run_in_order_and_inside_its_text() {
    // Arrange
    let count = 2_000_usize;
    let mut left = String::new();
    let mut right = String::new();
    for number in 0..count {
        if number % 3 == 0 {
            writeln!(left, "line {number}").expect("writing to a string cannot fail");
            writeln!(right, "changed {number}").expect("writing to a string cannot fail");
        } else {
            writeln!(left, "line {number}").expect("writing to a string cannot fail");
            writeln!(right, "line {number}").expect("writing to a string cannot fail");
        }
    }
    let with_nul = changes("a\0\nb\n", "a\0\nc\n");

    // Act
    let found = changes(&left, &right);

    // Assert
    assert_eq!(found.len(), count.div_ceil(3), "one run for each changed line");
    assert!(found.iter().all(|change| change.kind == ChangeMarkKind::Changed));
    assert!(found.windows(2).all(|pair| pair[0].range.end <= pair[1].range.start), "the runs are in order and do not overlap");
    for (index, change) in found.iter().enumerate() {
        let line = index * 3;
        let expected = line_range(&right, line..line + 1);
        assert_eq!(change.range, (ByteOffset::new(expected.start)..ByteOffset::new(expected.end)), "run {index}");
    }
    let expected_nul = line_range("a\0\nc\n", 1..2);
    assert_eq!(
        with_nul.iter().map(|change| (kind_of(change), change.range.clone())).collect::<Vec<_>>(),
        [("changed", ByteOffset::new(expected_nul.start)..ByteOffset::new(expected_nul.end))]
    );
}
