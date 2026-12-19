//! Unit tests for how far words reach.

use crate::word_lengths::{word_length_after, word_length_before, word_lengths_around};

/// The line that the tests look at.
const LINE: &str = "foo_1 (bär)  ";

/// Returns the characters before the byte `offset` of [`LINE`], from the nearest one on, and those after it.
fn around(offset: usize) -> (impl Iterator<Item = char>, impl Iterator<Item = char>) {
    let (before, after) = LINE.split_at_checked(offset).unwrap_or_default();
    (before.chars().rev(), after.chars())
}

#[test]
fn word_length_after_when_called_should_reach_the_start_of_the_next_word() {
    for (offset, expected) in [(0, 6), (3, 3), (5, 1), (6, 1), (7, 4), (11, 3), (12, 2), (14, 0)] {
        // Act
        let length = word_length_after(around(offset).1);

        // Assert
        assert_eq!(length, expected, "offset: {offset}");
    }
}

#[test]
fn word_length_before_when_called_should_reach_the_start_of_the_word_before() {
    for (offset, expected) in [(0, 0), (3, 3), (6, 6), (7, 1), (11, 4), (14, 3)] {
        // Act
        let length = word_length_before(around(offset).0);

        // Assert
        assert_eq!(length, expected, "offset: {offset}");
    }
}

#[test]
fn word_lengths_around_when_called_should_cover_the_run_at_the_place() {
    for (offset, expected) in [(0, (0, 5)), (2, (2, 3)), (5, (0, 1)), (6, (0, 1)), (10, (3, 1)), (14, (2, 0))] {
        // Act
        let (before, after) = around(offset);
        let lengths = word_lengths_around(before, after);

        // Assert
        assert_eq!(lengths, expected, "offset: {offset}");
    }
}

#[test]
fn word_lengths_when_a_line_break_is_reached_should_stop_before_it() {
    // Act
    let lengths = (word_length_after("ab \ncd".chars()), word_length_before(" ba\ndc".chars()), word_lengths_around("\nx".chars(), "\ny".chars()));

    // Assert
    assert_eq!(lengths, (3, 3, (0, 0)));
}
