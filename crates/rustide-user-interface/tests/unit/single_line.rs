//! Unit tests for [`single_line`].

use super::{CUT_OFF_MARK, MOST_CHARACTERS, single_line};

#[test]
fn single_line_when_the_text_has_line_breaks_should_show_each_as_one_space() {
    for (text, expected) in [("", ""), ("one line", "one line"), ("a\r\nb\nc\rd", "a b c d"), ("\r\n\r\n", "  "), ("a\u{2028}b\u{2029}c\u{85}d", "a b c d")] {
        assert_eq!(single_line(text), expected, "text: {text:?}");
    }
}

#[test]
fn single_line_when_the_text_is_far_too_long_should_cut_it_off() {
    // Arrange
    let longest = "é".repeat(MOST_CHARACTERS);
    let huge = format!("{longest}é\n");

    // Act
    let (kept, cut) = (single_line(&longest), single_line(&huge));

    // Assert
    assert_eq!(kept, longest);
    assert_eq!(cut, format!("{longest}{CUT_OFF_MARK}"));
}
