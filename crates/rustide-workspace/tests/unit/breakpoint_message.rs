//! Unit tests for [`BreakpointMessage`].

use super::{MessageName, MessagePiece};
use crate::{BreakpointMessage, BreakpointSettingsError};

/// Covers BREAKPOINT-084: values stand in braces, names behind a dollar sign, a doubled brace is a brace, and everything else is text.
#[test]
fn new_when_the_text_has_expressions_and_names_should_take_it_apart() {
    // Arrange
    let text = |words: &str| MessagePiece::Text(words.to_owned());
    let expression = |words: &str| MessagePiece::Expression(words.to_owned());
    let cases = [
        ("reached", vec![text("reached")]),
        ("round {round}", vec![text("round "), expression("round")]),
        ("{ cart.Count }{total}", vec![expression("cart.Count"), expression("total")]),
        ("{new int[] { 1, 2 }.Length} items", vec![expression("new int[] { 1, 2 }.Length"), text(" items")]),
        ("{{round}} costs 5 $", vec![text("{round} costs 5 $")]),
        ("in $FUNCTION, not $function", vec![text("in "), MessagePiece::Name(MessageName::Function), text(", not $function")]),
        ("$TID$TNAME", vec![MessagePiece::Name(MessageName::ThreadId), MessagePiece::Name(MessageName::ThreadName)]),
        ("$FUNCTIONS and $PRICE", vec![text("$FUNCTIONS and $PRICE")]),
    ];

    for (message, expected) in cases {
        // Act
        let taken = BreakpointMessage::new(message.to_owned());

        // Assert
        let pieces = taken.as_ref().map(|parsed| parsed.pieces().to_vec());
        assert_eq!(pieces, Ok(expected), "message: {message}");
        assert_eq!(taken.map(|parsed| parsed.text().to_owned()), Ok(message.to_owned()));
    }
}

/// Covers BREAKPOINT-080 and BREAKPOINT-084.
#[test]
fn new_when_the_text_makes_no_sense_should_say_why() {
    // Arrange
    let cases = [
        ("  ".to_owned(), BreakpointSettingsError::Empty),
        ("round {round".to_owned(), BreakpointSettingsError::UnbalancedBraces),
        ("round }".to_owned(), BreakpointSettingsError::UnbalancedBraces),
        ("round { }".to_owned(), BreakpointSettingsError::EmptyBraces),
        ("at $ADDRESS".to_owned(), BreakpointSettingsError::NameNotKnown { name: "$ADDRESS" }),
        ("at $TICK".to_owned(), BreakpointSettingsError::NameNotKnown { name: "$TICK" }),
        ("one\ntwo".to_owned(), BreakpointSettingsError::ControlCharacter),
        ("x".repeat(4_097), BreakpointSettingsError::TooLong),
    ];

    for (message, expected) in cases {
        // Act
        let taken = BreakpointMessage::new(message);

        // Assert
        assert_eq!(taken, Err(expected));
    }
    assert_eq!(BreakpointMessage::new("x".repeat(4_096)).map(|message| message.text().len()), Ok(4_096));
}

/// The frames that are asked for at each hit are only as many as the message names (BREAKPOINT-082).
#[test]
fn frame_count_when_the_message_names_callers_should_be_enough_for_them() {
    // Arrange
    let count_of = |message: &str| BreakpointMessage::new(message.to_owned()).map(|parsed| parsed.frame_count());

    // Act
    let counts = ["reached {round}", "$FUNCTION", "$CALLER", "$CALLSTACK $CALLER"].map(count_of);

    // Assert
    assert!(matches!(counts, [Ok(1), Ok(1), Ok(2), Ok(all)] if all > 2), "counts: {counts:?}");
}
