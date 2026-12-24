//! Unit tests for [`UnfinishedOutput`] (specs/debugger/running-and-stepping.md, DEBUGRUN-006).

use rustide_debug_adapter::OutputCategory;

use crate::unfinished_output::{HELD_CHARACTER_LIMIT, UnfinishedOutput};

/// Where the program of these tests writes.
const WRITTEN_IN: OutputCategory = OutputCategory::StandardOutput;

/// Covers DEBUGRUN-006: lines are handed on when they end, together with what was held of the first of them, and the rest is held.
#[test]
fn take_when_a_line_ends_should_hand_on_what_was_held_with_it() {
    // Arrange
    let mut output = UnfinishedOutput::default();
    let first = output.take(WRITTEN_IN, "3 it");

    // Act
    let second = output.take(WRITTEN_IN, "ems\ntotal 435\nbye");

    // Assert
    assert_eq!((first, second.as_deref()), (None, Some("3 items\ntotal 435\n")));
    assert!(output.is_held(WRITTEN_IN));
    assert_eq!(output.release(WRITTEN_IN).as_deref(), Some("bye"));
    assert!(!output.is_held(WRITTEN_IN));
}

/// Covers DEBUGRUN-006: the limit counts characters, not bytes, of what is held, however many pieces it came in, and counts from zero after it was reached.
#[test]
fn take_when_the_limit_is_reached_should_hand_on_everything_that_is_held() {
    // Arrange
    let mut output = UnfinishedOutput::default();
    let nearly_all = "ß".repeat(HELD_CHARACTER_LIMIT - 1);

    for round in 0..2 {
        // Act
        let before = output.take(WRITTEN_IN, &nearly_all);
        let at_limit = output.take(WRITTEN_IN, "?");

        // Assert
        assert_eq!(before, None, "round {round}");
        assert_eq!(at_limit, Some(format!("{nearly_all}?")), "round {round}");
        assert!(!output.is_held(WRITTEN_IN), "round {round}");
    }
}

/// Covers DEBUGRUN-006: a piece that ends a line and is long behind it hands on both, in order.
#[test]
fn take_when_a_long_rest_follows_a_line_end_should_hand_on_both() {
    // Arrange
    let mut output = UnfinishedOutput::default();
    let piece = format!("end\n{}", "x".repeat(HELD_CHARACTER_LIMIT));

    // Act
    let handed_on = output.take(WRITTEN_IN, &piece);

    // Assert
    assert_eq!(handed_on, Some(piece));
}

#[test]
fn take_when_there_is_no_text_should_hold_and_hand_on_nothing() {
    // Arrange
    let mut output = UnfinishedOutput::default();

    // Act
    let handed_on = output.take(WRITTEN_IN, "");

    // Assert
    assert_eq!(handed_on, None);
    assert!(!output.is_held(WRITTEN_IN));
    assert_eq!(output.release(WRITTEN_IN), None);
}

/// Covers DEBUGRUN-006: each category is held by itself, and what is left of all is handed on in the order in which they first wrote.
#[test]
fn release_all_when_several_categories_are_held_should_return_each_that_has_text() {
    // Arrange
    let mut output = UnfinishedOutput::default();
    for (category, text) in [(OutputCategory::StandardError, "for "), (OutputCategory::Debugger, "done\n"), (WRITTEN_IN, "bye")] {
        output.take(category, text);
    }

    // Act
    let released: Vec<_> = output.release_all().collect();

    // Assert
    assert_eq!(released, [(OutputCategory::StandardError, "for ".to_owned()), (WRITTEN_IN, "bye".to_owned())]);
    assert!(!output.is_held(WRITTEN_IN));
}
