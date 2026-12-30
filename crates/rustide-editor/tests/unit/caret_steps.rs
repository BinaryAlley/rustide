//! Unit tests for the caret step functions.

use super::{
    character_length_after, character_length_before, home_offset, indentation_length, word_deletion_length_after, word_deletion_length_before, word_step_after,
    word_step_before,
};

#[test]
fn character_lengths_when_called_should_count_a_crlf_as_one_character() {
    for (text, after, before) in [("", 0, 0), ("a", 1, 1), ("\u{e9}x\u{1f600}", 2, 4), ("\r\n", 2, 2), ("\n\r", 1, 1), ("\rx\n", 1, 1)] {
        // Act
        let lengths = (character_length_after(text.chars()), character_length_before(text.chars().rev()));

        // Assert
        assert_eq!(lengths, (after, before), "text: {text:?}");
    }
}

#[test]
fn word_steps_when_called_should_pass_a_word_with_its_spaces_or_one_line_break() {
    let cases = [("", 0, 0), ("one  two", 5, 3), ("one two ", 4, 4), ("\r\none\r\n", 2, 2), ("\n\n", 1, 1), ("  \nx,", 2, 1), ("x\n  ", 1, 2)];
    for (text, after, before) in cases {
        // Act
        let steps = (word_step_after(text.chars()), word_step_before(text.chars().rev()));

        // Assert
        assert_eq!(steps, (after, before), "text: {text:?}");
    }
}

/// Covers EDITOR-065.
#[test]
fn word_deletion_length_after_when_called_should_reach_the_next_word_or_sign() {
    let cases = [
        ("", 0),
        ("two three", 4),
        ("    three", 4),
        ("two, three", 3),
        (", three", 2),
        ("(two) three", 1),
        ("two) three", 3),
        ("two", 3),
        ("two  \n  three", 5),
        ("\n   two", 4),
        ("\r\n\t two", 4),
        ("\n\n  two", 1),
        ("\n  \n  two", 3),
        ("\n", 1),
    ];
    for (text, expected) in cases {
        // Act
        let length = word_deletion_length_after(text.chars());

        // Assert
        assert_eq!(length, expected, "text: {text:?}");
    }
}

/// Covers EDITOR-065: the cases that were observed (question 40), and what they leave open.
#[test]
fn word_deletion_length_before_when_called_should_reach_back_to_the_start_of_the_word_or_signs() {
    let cases = [
        ("", 0),
        ("one ", 4),
        ("one t", 1),
        ("one", 3),
        ("one two   ", 6),
        ("one(", 1),
        ("one(two)", 1),
        ("one, ", 2),
        ("one\n   ", 3),
        ("   ", 3),
        ("one two three\n", 6),
        ("one two three\r\n", 7),
        ("one\n", 4),
        ("one(two) three\n", 6),
        ("one two  \n", 6),
        ("one\n\n", 1),
        ("one\r\n\r\n", 2),
        ("\n", 1),
    ];
    for (text, expected) in cases {
        // Act
        let length = word_deletion_length_before(text.chars().rev());

        // Assert
        assert_eq!(length, expected, "text: {text:?}");
    }
}

#[test]
fn home_offset_when_called_should_go_to_the_text_first_and_then_to_the_start() {
    for (line, caret, expected) in [("  \tone", 5, 3), ("  \tone", 3, 0), ("  \tone", 1, 3), ("one", 2, 0), ("one", 0, 0), ("   ", 3, 0), ("", 0, 0)] {
        // Act
        let offset = home_offset(line.chars(), caret);

        // Assert
        assert_eq!(offset, expected, "line: {line:?}, caret: {caret}");
        assert!([0, indentation_length(line.chars())].contains(&offset), "line: {line:?}, caret: {caret}");
    }
}
