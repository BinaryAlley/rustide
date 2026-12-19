//! Unit tests for [`LineEnding`].

use crate::LineEnding;

#[test]
fn detect_when_texts_differ_should_find_the_first_line_ending() {
    // Arrange
    let cases = [
        ("one\ntwo\r\n", Some(LineEnding::LineFeed)),
        ("one\r\ntwo\n", Some(LineEnding::CarriageReturnLineFeed)),
        ("one\rtwo", Some(LineEnding::CarriageReturn)),
        ("one line", None),
        ("", None),
    ];

    for (text, expected) in cases {
        // Act
        let detected = LineEnding::detect(text);

        // Assert
        assert_eq!(detected, expected, "text: {text:?}");
    }
}

#[test]
fn as_str_and_name_when_called_should_match_the_line_ending() {
    // Arrange
    let cases = [(LineEnding::LineFeed, "\n", "LF"), (LineEnding::CarriageReturnLineFeed, "\r\n", "CRLF"), (LineEnding::CarriageReturn, "\r", "CR")];

    for (line_ending, characters, name) in cases {
        // Act
        let written = (line_ending.as_str(), line_ending.name());

        // Assert
        assert_eq!(written, (characters, name));
    }
}

#[test]
fn of_system_when_called_should_be_the_one_new_files_get_here() {
    // Act
    let line_ending = LineEnding::of_system();

    // Assert
    assert_eq!(line_ending == LineEnding::CarriageReturnLineFeed, cfg!(windows));
}
