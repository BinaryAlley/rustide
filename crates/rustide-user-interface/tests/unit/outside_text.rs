//! Unit tests for [`outside_text`].

use crate::outside_text::{MOST_CHARACTERS_IN_A_LINE, MOST_LINES, outside_text};

#[test]
fn outside_text_when_called_should_keep_each_line_that_says_something() {
    let long = "x".repeat(MOST_CHARACTERS_IN_A_LINE);
    let cases = [
        ("nothing", String::new(), None),
        ("only white space", " \r\n\t\n \n".to_owned(), None),
        ("one line", "The project is broken.".to_owned(), Some("The project is broken.".to_owned())),
        ("empty lines and both line ends", "\nfirst\r\n\r\nsecond\n\n".to_owned(), Some("first\nsecond".to_owned())),
        ("a tab", "a\tb".to_owned(), Some("a b".to_owned())),
        ("characters that disguise", "a\u{202e}b\u{2066}c\u{0}d\re\u{1b}f".to_owned(), Some("a\u{fffd}b\u{fffd}c\u{fffd}d\u{fffd}e\u{fffd}f".to_owned())),
        ("a line that just fits", long.clone(), Some(long.clone())),
        ("a line that is too long", format!("{long}y\nz"), Some(format!("{long}...\nz"))),
    ];

    for (case, text, expected) in cases {
        // Act
        let shown = outside_text(&text);

        // Assert
        assert_eq!(shown.map(|shown| shown.to_string()), expected, "case: {case}");
    }
}

#[test]
fn outside_text_when_there_are_too_many_lines_should_say_that_some_are_missing() {
    // Arrange
    let as_many_as_fit = vec!["line"; MOST_LINES].join("\n");
    let too_many = format!("{as_many_as_fit}\n\nlast");

    // Act
    let (whole, cut) = (outside_text(&as_many_as_fit), outside_text(&too_many));

    // Assert
    assert_eq!(whole.as_deref(), Some(as_many_as_fit.as_str()));
    assert_eq!(cut.as_deref(), Some(format!("{as_many_as_fit}\n...").as_str()));
}

#[test]
fn outside_text_when_a_line_is_of_a_megabyte_should_cut_it() {
    // Arrange
    let text = "\u{1d11e}".repeat(1 << 18);

    // Act
    let shown = outside_text(&text).expect("the text says something");

    // Assert
    assert_eq!(shown.chars().count(), MOST_CHARACTERS_IN_A_LINE + "...".len());
}

#[test]
fn outside_text_when_given_any_character_should_have_no_control_characters_but_the_ends_of_lines() {
    for character in ('\0'..='\u{ffff}').filter(|character| *character != '\n') {
        // Act
        let shown = outside_text(&format!("a{character}b")).expect("the text says something");

        // Assert
        assert_eq!(shown.chars().count(), 3, "{character:?} stays one character on the same line: {shown:?}");
        assert!(!shown.chars().any(char::is_control), "{character:?}: {shown:?}");
    }
}
