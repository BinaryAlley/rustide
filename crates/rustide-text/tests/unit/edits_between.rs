//! Unit tests for [`edits_between`].

use proptest::prelude::*;

use crate::{ByteOffset, LineComparison, TextEdit, TextSnapshot, TextVersion, apply_edits, edits_between};

/// Returns the edits that make `old` into `new`.
fn edits(old: &str, new: &str) -> Vec<TextEdit> {
    let (old_text, new_text) = (TextSnapshot::new(old, TextVersion::default()), TextSnapshot::new(new, TextVersion::default()));
    edits_between(&old_text, &new_text, &LineComparison::new(&old_text, &new_text))
}

/// Returns an edit of the bytes `start..end`.
fn edit(start: usize, end: usize, text: &str) -> TextEdit {
    TextEdit::new(ByteOffset::new(start)..ByteOffset::new(end), text.to_owned())
}

/// Covers OUTSIDE-011: only what differs is replaced, and lines that are added go right before the line that follows them.
#[test]
fn edits_between_when_little_differs_should_replace_only_that() {
    let cases: [(&str, &str, &str, &[TextEdit]); 8] = [
        ("equal", "a\nb", "a\nb", &[]),
        ("a word in a line", "a\nold text\nc", "a\nnew text\nc", &[edit(2, 5, "new")]),
        ("a line more", "a\nc", "a\nb\nc", &[edit(2, 2, "b\n")]),
        ("a line more at the start", "b", "a\nb", &[edit(0, 0, "a\n")]),
        ("a line less", "a\nb\nc", "a\nc", &[edit(2, 4, "")]),
        ("a line more at the end", "a", "a\nb", &[edit(1, 1, "\nb")]),
        ("other line breaks", "a\nb\n", "a\r\nb\r\n", &[edit(1, 1, "\r"), edit(3, 3, "\r")]),
        ("two places", "a\nb\nc\nd", "x\nb\nc\ny", &[edit(0, 1, "x"), edit(6, 7, "y")]),
    ];
    for (case, old, new, expected) in cases {
        // Act
        let found = edits(old, new);

        // Assert
        assert_eq!(found, expected, "{case}");
    }
}

/// Lines with several kinds of line breaks, among them characters of several bytes.
fn texts() -> impl Strategy<Value = String> {
    let line = prop::sample::select(vec!["", "a", "ab", "\u{f6}", "\u{f6}\u{fc}", "\u{1F600}b", "}"]);
    let line_break = prop::sample::select(vec!["\n", "\r\n", "\r"]);
    prop::collection::vec((line, line_break), 0..10).prop_map(|lines| lines.into_iter().flat_map(|(text, end)| [text, end]).collect())
}

proptest! {
    /// Covers OUTSIDE-011: whatever the texts are, the edits make exactly the new one, line breaks included.
    #[test]
    fn edits_between_when_given_any_two_texts_should_make_the_one_into_the_other(old in texts(), new in texts()) {
        // Act
        let found = edits(&old, &new);

        // Assert
        prop_assert_eq!(apply_edits(&old, &found), Ok(new));
    }
}
