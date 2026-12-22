//! Unit tests for [`single_line`].

use super::{CUT_OFF_MARK, MOST_CHARACTERS, single_line, single_line_of_parts};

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

/// Covers GODEF-018: the parts are joined as one text is shown, and each one ends where the joined line has it, in bytes.
#[test]
fn single_line_of_parts_when_parts_are_joined_should_say_where_each_ends() {
    // Arrange
    let cases: [(&[&str], &str, &[usize]); 5] = [
        (&[], "", &[]),
        (&["", ""], "", &[0, 0]),
        (&["é", "b", ""], "éb", &[2, 3, 3]),
        (&["a\r", "\nb", "\r", "c\n"], "a b c ", &[2, 3, 4, 6]),
        (&["a\r\n", "\nb"], "a  b", &[2, 4]),
    ];

    for (parts, expected, expected_ends) in cases {
        // Act
        let mut ends = Vec::new();
        let line = single_line_of_parts(parts.iter().copied(), |end| ends.push(end));

        // Assert
        assert_eq!((line.as_ref(), ends.as_slice()), (expected, expected_ends), "parts: {parts:?}");
        assert_eq!(line, single_line(&parts.concat()), "parts: {parts:?}");
    }
}

/// Covers GODEF-018: a line that is cut off ends its last part before the mark, and the parts behind the cut are not told.
#[test]
fn single_line_of_parts_when_the_line_is_cut_off_should_end_the_last_part_before_the_mark() {
    // Arrange
    let (first, second) = ("é".repeat(MOST_CHARACTERS - 1), "abc");
    let parts = [first.as_str(), second, "never shown"];

    // Act
    let mut ends = Vec::new();
    let line = single_line_of_parts(parts, |end| ends.push(end));

    // Assert
    assert_eq!(line, format!("{first}a{CUT_OFF_MARK}"));
    assert_eq!(ends, [first.len(), first.len() + 1]);
    assert_eq!(line, single_line(&parts.concat()));
}

/// Covers GODEF-018: a line that is exactly as long as a list shows at most is not cut off, also when a line break ends it in two characters.
#[test]
fn single_line_of_parts_when_the_line_just_fits_should_not_cut_it_off() {
    // Arrange
    let first = "x".repeat(MOST_CHARACTERS - 1);
    let parts = [first.as_str(), "\r", "\n", ""];

    // Act
    let mut ends = Vec::new();
    let line = single_line_of_parts(parts, |end| ends.push(end));

    // Assert
    assert_eq!(line, format!("{first} "));
    assert_eq!(ends, [MOST_CHARACTERS - 1, MOST_CHARACTERS, MOST_CHARACTERS, MOST_CHARACTERS]);
}
