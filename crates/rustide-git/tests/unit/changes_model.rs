//! Unit tests for how texts from a repository are drawn.

use crate::changes_model::{shown_in_lines, shown_on_one_line};

/// Covers GITBASE-090: each control character and each mark that turns the direction of writing is one replacement character, and nothing else changes.
#[test]
fn shown_on_one_line_when_a_text_holds_hostile_characters_should_replace_each_of_them() {
    // Arrange
    let turning = "\u{061C}\u{200E}\u{200F}\u{202A}\u{202B}\u{202C}\u{202D}\u{202E}\u{2066}\u{2067}\u{2068}\u{2069}";
    let cases = [
        ("control characters", "Ada \u{1b}[31mRed\u{7}\r\n", "Ada \u{FFFD}[31mRed\u{FFFD}\u{FFFD}\u{FFFD}".to_owned()),
        ("marks", turning, "\u{FFFD}".repeat(12)),
        ("ends of lines and paragraphs", "a\u{85}b\u{2028}c\u{2029}", "a\u{FFFD}b\u{FFFD}c\u{FFFD}".to_owned()),
        ("letters written from the right, and joined pictures", "עדה 👩\u{200D}💻", "עדה 👩\u{200D}💻".to_owned()),
        ("nothing", "", String::new()),
    ];

    for (case, text, expected) in cases {
        // Act
        let shown = shown_on_one_line(text);

        // Assert
        assert_eq!(shown, expected, "case: {case}");
    }
}

/// Covers GITBASE-090: a message keeps its lines and its tabs, however the lines end.
#[test]
fn shown_in_lines_when_a_message_has_lines_should_keep_them_and_replace_the_rest() {
    // Act
    let shown = shown_in_lines("one\r\n\ttwo\n\u{202E}eerht\rfour\u{0}");

    // Assert
    assert_eq!(shown, "one\n\ttwo\n\u{FFFD}eerht\u{FFFD}four\u{FFFD}");
}
