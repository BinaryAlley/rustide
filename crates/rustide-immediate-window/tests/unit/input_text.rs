//! Unit tests for what can be run in the sheet.

use super::*;

/// Covers IMMEDIATE-022: a text ends its lines in each of the three ways, also mixed, and the last line break begins no further line.
#[test]
fn split_lines_when_the_line_breaks_differ_should_return_every_line() {
    let cases: [(&str, &[&str]); 6] = [
        ("", &[""]),
        ("one", &["one"]),
        ("one\r\ntwo\nthree\rfour", &["one", "two", "three", "four"]),
        ("one\n\ntwo\r\n", &["one", "", "two"]),
        ("\n", &[""]),
        ("ä\n\n", &["ä", ""]),
    ];
    for (text, expected) in cases {
        // Arrange

        // Act
        let lines: Vec<&str> = split_lines(text).collect();

        // Assert
        assert_eq!(lines, expected, "{text:?}");
    }
}

/// Covers IMMEDIATE-003: one question mark in front and the white space around it are not for the debugger. One inside the line is.
#[test]
fn expression_of_when_a_question_mark_is_in_front_should_leave_it_out() {
    for (line, expected) in [("depth", "depth"), ("? name ", "name"), ("?name", "name"), (" ?\tname", "name"), ("a ? b : c", "a ? b : c"), (" ? ", "")] {
        // Arrange

        // Act
        let expression = expression_of(line);

        // Assert
        assert_eq!(expression, expected, "{line:?}");
    }
}

/// Covers IMMEDIATE-034: what is completed begins where the expression does, and keeps the white space behind it.
#[test]
fn input_start_when_a_question_mark_or_white_space_is_in_front_should_be_behind_it() {
    for (line, expected) in [("", ""), ("a ", "a "), (" ?\t\u{e9} + ", "\u{e9} + "), ("??a", "?a"), (" ? ", ""), ("  ", "")] {
        // Arrange

        // Act
        let start = input_start(line);

        // Assert
        assert_eq!(line.get(start..), Some(expected), "{line:?}");
    }
}

/// Covers IMMEDIATE-022: tabs and line breaks are the only control characters that a text can have, and a line has no line break.
#[test]
fn check_line_when_a_character_cannot_be_seen_should_return_an_error() {
    // Arrange
    let longest = "ä".repeat(MAXIMUM_CHARACTERS);

    // Act
    let results = ["\tdepth", "one\ntwo", "a\u{7f}", "a\u{200f}", &longest].map(|text| (check_text(text).is_ok(), check_line(text).is_ok()));

    // Assert
    assert_eq!(results, [(true, true), (true, false), (false, false), (false, false), (true, true)]);
}
