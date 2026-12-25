//! Unit tests for [`ConsoleScreen`].

use crate::{ConsoleScreen, MAXIMUM_SCREEN_LINE_LENGTH, MAXIMUM_SCREEN_LINES};

/// Returns `lines` as the console host sends them.
fn sent(lines: &[&str]) -> Vec<String> {
    lines.iter().copied().map(str::to_owned).collect()
}

/// Covers DEBUGRUN-148: nothing in a line can break it, and nothing can make it read otherwise than it is.
#[test]
fn from_lines_when_lines_have_control_characters_and_direction_marks_should_clean_them() {
    // Arrange
    let cases = [
        ("plain text stays", "Name: Zoë 𝄞", "Name: Zoë 𝄞"),
        ("spaces at the beginning stay", "   7", "   7"),
        ("an escape sequence", "a\u{1b}[31mred", "a [31mred"),
        ("NUL, tab and DEL", "a\0b\tc\u{7f}d", "a b c d"),
        ("line breaks", "a\nb\rc", "a b c"),
        ("control characters behind ASCII", "a\u{85}b\u{9b}c", "a b c"),
        ("separators of lines and paragraphs", "a\u{2028}b\u{2029}c", "a b c"),
        ("overrides", "a\u{202a}b\u{202b}c\u{202c}d\u{202d}e\u{202e}f", "abcdef"),
        ("isolates", "a\u{2066}b\u{2067}c\u{2068}d\u{2069}e", "abcde"),
        ("single marks", "a\u{200e}b\u{200f}c\u{61c}d", "abcd"),
    ];

    for (case, line, expected) in cases {
        // Act
        let screen = ConsoleScreen::from_lines(sent(&[line]));

        // Assert
        assert_eq!(screen.lines(), [expected], "case: {case}");
    }
}

/// Covers DEBUGRUN-148: spaces at the end of a line and empty lines at the end are left out, those between lines stay.
#[test]
fn from_lines_when_the_end_is_empty_should_leave_it_out() {
    // Arrange
    let lines = sent(&["", "Name?   ", "", "yes", "   ", "", "\u{200e}"]);

    // Act
    let screen = ConsoleScreen::from_lines(lines);

    // Assert
    assert_eq!(screen.lines(), ["", "Name?", "", "yes"]);
}

/// Covers DEBUGRUN-148: the last lines and the first characters are kept, whatever the host sends.
#[test]
fn from_lines_when_there_is_too_much_should_keep_the_last_lines_and_the_first_characters() {
    // Arrange
    let long_line = format!("{}{}", "é".repeat(MAXIMUM_SCREEN_LINE_LENGTH), "left out");
    let mut lines: Vec<String> = (0..MAXIMUM_SCREEN_LINES + 5).map(|number| format!("line {number}")).collect();
    lines.push(long_line);

    // Act
    let screen = ConsoleScreen::from_lines(lines);

    // Assert
    assert_eq!(screen.lines().len(), MAXIMUM_SCREEN_LINES);
    assert_eq!(screen.lines().first().map(String::as_str), Some("line 6"));
    assert_eq!(screen.lines().last(), Some(&"é".repeat(MAXIMUM_SCREEN_LINE_LENGTH)));
}
