//! Unit tests for cleaning what the client of a container engine printed (CONTAINERS-113).

use crate::clean_text::{ERROR_LINE_LIMIT, LINE_LIMIT, LONG_LINE_LIMIT, clean_line, clean_lines};

/// Covers CONTAINERS-113.
#[test]
fn clean_line_when_the_text_holds_escape_sequences_should_remove_each_as_a_whole() {
    // Arrange
    let cases = [
        ("a color", "\u{1b}[31mred\u{1b}[0m", "red"),
        ("a title of the terminal ended by a bell", "\u{1b}]0;title\u{7}name", "name"),
        ("a title ended by the string end", "\u{1b}]8;;http://example.test\u{1b}\\link", "link"),
        ("a device control string", "\u{1b}Pq#0;2;0;0;0\u{1b}\\after", "after"),
        ("a sequence of two characters", "\u{1b}cweb\u{1b}(Bshop", "webshop"),
        ("the one-byte start of a sequence", "\u{9b}2Jweb", "web"),
        ("a sequence that never ends", "web\u{1b}[31", "web"),
        ("an escape at the end", "web\u{1b}", "web"),
    ];

    for (case, text, expected) in cases {
        // Act
        let cleaned = clean_line(text, LINE_LIMIT);

        // Assert
        assert_eq!(cleaned, expected, "case: {case}");
    }
}

/// Covers CONTAINERS-113.
#[test]
fn clean_line_when_the_text_holds_control_and_direction_characters_should_remove_them_and_turn_a_tab_into_a_space() {
    // Arrange
    let cases = [
        ("a tab", "web\tshop", "web shop"),
        ("line breaks", "web\r\nshop\n", "webshop"),
        ("a null and a bell", "we\u{0}b\u{7}", "web"),
        ("a delete and a control of the second set", "we\u{7f}b\u{85}", "web"),
        ("an override of the direction", "\u{202e}pohs\u{202c}", "pohs"),
        ("an isolate of the direction", "\u{2066}web\u{2069}\u{2067}shop\u{2068}", "webshop"),
        ("letters of other scripts", "магазин 店", "магазин 店"),
        ("nothing", "", ""),
    ];

    for (case, text, expected) in cases {
        // Act
        let cleaned = clean_line(text, LINE_LIMIT);

        // Assert
        assert_eq!(cleaned, expected, "case: {case}");
    }
}

/// Covers CONTAINERS-113: the boundaries of the length.
#[test]
fn clean_line_when_the_text_is_longer_than_the_limit_should_cut_it_after_the_limit_with_three_dots() {
    // Arrange
    let cases = [
        (LINE_LIMIT - 1, LINE_LIMIT, false),
        (LINE_LIMIT, LINE_LIMIT, false),
        (LINE_LIMIT + 1, LINE_LIMIT, true),
        (LONG_LINE_LIMIT + 9, LONG_LINE_LIMIT, true),
    ];

    for (length, limit, is_cut) in cases {
        let text = "é".repeat(length);

        // Act
        let cleaned = clean_line(&text, limit);

        // Assert
        let expected = if is_cut { format!("{}...", "é".repeat(limit)) } else { text };
        assert_eq!(cleaned, expected, "length: {length}");
    }
}

/// Covers CONTAINERS-113: what is removed does not count as length.
#[test]
fn clean_line_when_only_what_is_removed_makes_the_text_long_should_not_cut_it() {
    // Arrange
    let text = format!("{}web", "\u{1b}[0m".repeat(LINE_LIMIT));

    // Act
    let cleaned = clean_line(&text, LINE_LIMIT);

    // Assert
    assert_eq!(cleaned, "web");
}

/// Covers CONTAINERS-113.
#[test]
fn clean_lines_when_the_text_has_several_lines_should_keep_the_line_breaks_and_clean_each_line() {
    // Arrange
    let text = "\r\nCannot connect to the engine.\r\n\u{1b}[31mIs it\trunning?\u{1b}[0m\n\n";

    // Act
    let cleaned = clean_lines(text, ERROR_LINE_LIMIT);

    // Assert
    assert_eq!(cleaned, "Cannot connect to the engine.\nIs it running?");
}

/// Covers CONTAINERS-113: an error of the client is cut after 20 lines.
#[test]
fn clean_lines_when_the_text_has_more_lines_than_the_limit_should_keep_the_first_ones() {
    // Arrange
    let numbered: Vec<String> = (1..=ERROR_LINE_LIMIT + 5).map(|number| format!("line {number}\n")).collect();
    let text = numbered.concat();

    // Act
    let cleaned = clean_lines(&text, ERROR_LINE_LIMIT);

    // Assert
    let lines: Vec<&str> = cleaned.lines().collect();
    assert_eq!(lines.len(), ERROR_LINE_LIMIT);
    assert_eq!((lines.first().copied(), lines.last().copied()), (Some("line 1"), Some("line 20")));
}

/// Covers CONTAINERS-113: each line of an error is cut like a text of one line.
#[test]
fn clean_lines_when_a_line_is_longer_than_a_line_may_be_should_cut_that_line() {
    // Arrange
    let text = format!("{}\nshort", "x".repeat(LINE_LIMIT + 1));

    // Act
    let cleaned = clean_lines(&text, ERROR_LINE_LIMIT);

    // Assert
    assert_eq!(cleaned, format!("{}...\nshort", "x".repeat(LINE_LIMIT)));
}
