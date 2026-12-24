//! Unit tests for [`TypedWord`].

use std::time::{Duration, Instant};

use crate::typed_word::TypedWord;

/// Covers SETREE-037: a letter is added to the word before the pause is over, and begins a new one from then on, counted from the letter before.
#[test]
fn after_when_a_letter_follows_should_add_it_only_before_the_pause_is_over() {
    // Arrange
    let begun = Instant::now();
    let first = TypedWord::after(None, "a", begun);
    let second_at = begun + Duration::from_millis(500);
    let second = TypedWord::after(Some(&first), "b", second_at);
    let cases = [(0, "abC"), (500, "abC"), (599, "abC"), (600, "C"), (700, "C"), (60_000, "C")];

    for (pause, expected) in cases {
        // Act
        let word = TypedWord::after(Some(&second), "C", second_at + Duration::from_millis(pause));

        // Assert
        assert_eq!(word.text(), expected, "after {pause} ms");
    }
    assert_eq!((first.text(), second.text()), ("a", "ab"));
}
