//! Unit tests for the words of a debugger in Rustide's own text (DEBUGRUN-083).

use super::{characters_in_one_line, in_one_line};

/// Covers DEBUGRUN-083: each line break, of which a carriage return with a line feed is one, and every other control character is one space; all else stays.
#[test]
fn in_one_line_when_the_words_have_control_characters_should_put_a_space_for_each() {
    let cases = [
        ("no such file: Größe.dll", "no such file: Größe.dll"),
        ("one\ntwo\rthree\r\nfour", "one two three four"),
        ("one\n\r\n\r\rtwo", "one    two"),
        ("a\tb\0c\u{1b}[31md\u{7f}e\u{85}f", "a b c [31md e f"),
        ("a\u{2028}b\u{2029}c", "a b c"),
        ("", ""),
    ];
    for (words, expected) in cases {
        // Act
        let line = in_one_line(words);

        // Assert
        assert_eq!(line, expected, "{words:?}");
    }
}

/// Covers DEBUGRUN-083: the words are cut after 4,096 characters, whatever a character takes, and a line break counts as the space that it becomes.
#[test]
fn in_one_line_when_the_words_are_long_should_keep_the_first_of_them() {
    for (words, expected_count) in [("ß".repeat(4_095), 4_095), ("ß".repeat(4_096), 4_096), ("ß".repeat(4_097), 4_096), ("\r\n".repeat(5_000), 4_096)] {
        // Act
        let line = in_one_line(&words);

        // Assert
        assert_eq!(line.chars().count(), expected_count);
    }
}

/// Covers VARIABLES-067: the characters are those of the same line, however long the words are.
#[test]
fn characters_in_one_line_when_the_words_are_long_should_give_all_of_them() {
    // Arrange
    let words = "a\r\nb\t".repeat(10_000);

    // Act
    let line: String = characters_in_one_line(&words).collect();

    // Assert
    assert_eq!(line, "a b ".repeat(10_000));
}
