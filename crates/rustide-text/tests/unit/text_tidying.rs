//! Unit tests for [`TextTidying`].

use crate::{ByteOffset, FinalLineBreak, LineEnding, TextSnapshot, TextTidying, TextVersion, apply_edits};

/// Returns `text` as `tidying` leaves it when the ends of selections stand at `carets`.
fn tidied(tidying: TextTidying, text: &str, carets: &[usize]) -> String {
    let offsets: Vec<ByteOffset> = carets.iter().copied().map(ByteOffset::new).collect();
    let edits = tidying.edits(&TextSnapshot::new(text, TextVersion::default()), &offsets);
    apply_edits(text, &edits).expect("the edits fit the text")
}

/// Covers CONVENTION-040 and CONVENTION-042: spaces and tabs before the breaks of every kind go, but nothing that stands before a caret in its line.
#[test]
fn edits_when_white_space_is_trimmed_should_leave_what_stands_before_a_caret() {
    // Arrange
    let trimming = TextTidying { trims_trailing_white_space: true, final_line_break: None };
    let cases: [(&str, &[usize], &str); 9] = [
        ("", &[], ""),
        ("a \t\r\nb  \rc \n  \n d ", &[], "a\r\nb\rc\n\n d"),
        ("a\u{a0} \nb\u{c}\n", &[], "a\u{a0}\nb\u{c}\n"),
        ("a   \nb  \n", &[2], "a \nb\n"),
        ("a   \nb  \n", &[4], "a   \nb\n"),
        ("a   \nb  \n", &[0], "a\nb\n"),
        ("a   \nb  \n", &[5], "a\nb\n"),
        ("    ", &[4], "    "),
        ("a   \nb  \n", &[7, 3], "a  \nb \n"),
    ];

    for (text, carets, expected) in cases {
        // Act
        let left = tidied(trimming, text, carets);

        // Assert
        assert_eq!(left, expected, "{text:?} with {carets:?}");
    }
}

/// Covers CONVENTION-041.
#[test]
fn edits_when_the_last_line_needs_a_break_should_add_one_unless_the_text_is_empty() {
    // Arrange
    let present = Some(FinalLineBreak::Present(LineEnding::CarriageReturnLineFeed));
    let cases: [(bool, &str, &[usize], &str); 9] = [
        (false, "", &[], ""),
        (false, "a", &[1], "a\r\n"),
        (false, "a\n", &[], "a\n"),
        (false, "a\r", &[], "a\r"),
        (false, "a\n  ", &[], "a\n  \r\n"),
        (true, "a  ", &[], "a\r\n"),
        (true, "a  ", &[2], "a \r\n"),
        (true, "a\n  ", &[], "a\n"),
        (true, "  ", &[], ""),
    ];

    for (trims, text, carets, expected) in cases {
        // Act
        let left = tidied(TextTidying { trims_trailing_white_space: trims, final_line_break: present }, text, carets);

        // Assert
        assert_eq!(left, expected, "{text:?} with {carets:?}, {trims}");
    }
}

/// Covers CONVENTION-041 and CONVENTION-042.
#[test]
fn edits_when_the_text_may_not_end_with_a_break_should_take_all_behind_the_carets() {
    // Arrange
    let absent = Some(FinalLineBreak::Absent);
    let cases: [(bool, &str, &[usize], &str); 9] = [
        (false, "a\r\n\n\r", &[], "a"),
        (false, "a", &[], "a"),
        (false, "a \n", &[], "a "),
        (false, "a\n\n\n", &[2], "a\n"),
        (false, "a\n", &[2], "a\n"),
        (false, "\n\n", &[], ""),
        (true, "a \n \n", &[], "a"),
        (true, "a \n \n ", &[1], "a"),
        (true, "b \na \n   \n\n", &[8], "b\na\n  "),
    ];

    for (trims, text, carets, expected) in cases {
        // Act
        let left = tidied(TextTidying { trims_trailing_white_space: trims, final_line_break: absent }, text, carets);

        // Assert
        assert_eq!(left, expected, "{text:?} with {carets:?}, {trims}");
    }
}
