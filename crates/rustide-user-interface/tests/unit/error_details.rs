//! Unit tests for the lines of the details of an entry (ERRORLIST-029).

use super::{LINE_LENGTH, MOST_CHARACTERS, detail_lines, has_details};

/// Covers ERRORLIST-029: only a text with several lines, or with more than a line can hold, has details. White space at its end is nothing to show.
#[test]
fn has_details_when_a_text_is_given_should_tell_whether_there_is_more_to_show() {
    // Arrange
    let cases = [
        (String::new(), false),
        ("broken".to_owned(), false),
        ("broken\r\n\r\n".to_owned(), false),
        ("x".repeat(LINE_LENGTH), false),
        (format!("{}   ", "x".repeat(LINE_LENGTH)), false),
        ("ä".repeat(LINE_LENGTH), false),
        ("x".repeat(LINE_LENGTH + 1), true),
        ("broken\nhere".to_owned(), true),
        ("broken\rhere".to_owned(), true),
    ];

    for (text, expected) in cases {
        // Act
        let lines = detail_lines(&text);

        // Assert
        assert_eq!((has_details(&text), !lines.is_empty()), (expected, expected), "text: {text:?}");
    }
}

/// Covers ERRORLIST-029: every kind of line break begins a new line, an empty line stays, and so do the spaces at the beginning of a line.
#[test]
fn detail_lines_when_the_text_has_line_breaks_should_be_its_lines() {
    // Act
    let lines = detail_lines("one\r\ntwo\rthree\n\n    four  \n\n");

    // Assert
    assert_eq!(lines, ["one", "two", "three", "", "    four"]);
}

/// Covers ERRORLIST-029: a line that is too long goes on behind a space, and no word of it is lost.
#[test]
fn detail_lines_when_a_line_is_too_long_should_break_it_between_words() {
    // Arrange
    let text = vec!["argument"; 60].join(" ");

    // Act
    let lines = detail_lines(&text);

    // Assert
    assert!(lines.len() > 1 && lines.iter().all(|line| line.chars().count() <= LINE_LENGTH), "{lines:?}");
    assert_eq!(lines.join(" "), text);
}

/// Covers ERRORLIST-029: a line without a space is broken anywhere, between characters and not within one, and a word that just fits is not broken.
#[test]
fn detail_lines_when_a_line_has_no_space_should_break_it_anywhere() {
    // Arrange
    let word = "ä".repeat(LINE_LENGTH);

    // Act
    let unbroken = detail_lines(&word.repeat(2));
    let just_fits = detail_lines(&format!("{word} b"));

    // Assert
    assert_eq!(unbroken, [word.clone(), word.clone()]);
    assert_eq!(just_fits, [word, "b".to_owned()]);
}

/// Covers ERRORLIST-029: of a text that never ends only the beginning is shown, which says so.
#[test]
fn detail_lines_when_the_text_is_very_long_should_cut_it_off() {
    for text in ["x".repeat(MOST_CHARACTERS * 3), "\u{1f980}\n".repeat(MOST_CHARACTERS), format!("a{}b", " ".repeat(MOST_CHARACTERS * 2))] {
        // Act
        let lines = detail_lines(&text);

        // Assert
        let shown: usize = lines.iter().map(|line| line.chars().count()).sum();
        assert!(shown <= MOST_CHARACTERS + 3 && lines.len() <= MOST_CHARACTERS, "{shown} characters on {} lines", lines.len());
        assert!(lines.last().is_some_and(|line| line.ends_with("...")), "last line: {:?}", lines.last());
        assert!(lines.iter().all(|line| line.chars().count() <= LINE_LENGTH));
    }
}
