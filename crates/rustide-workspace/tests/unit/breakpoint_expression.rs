//! Unit tests for [`BreakpointExpression`].

use crate::{BreakpointExpression, BreakpointSettingsError, ExpressionKind};

/// Covers BREAKPOINT-080.
#[test]
fn new_when_called_should_take_only_one_short_line_with_something_in_it() {
    // Arrange
    let cases = [
        ("round == 3".to_owned(), None),
        ("x".repeat(4_096), None),
        ("x".repeat(4_097), Some(BreakpointSettingsError::TooLong)),
        (" ".to_owned(), Some(BreakpointSettingsError::Empty)),
        ("round\u{0}".to_owned(), Some(BreakpointSettingsError::ControlCharacter)),
        ("round\u{2028}== 3".to_owned(), Some(BreakpointSettingsError::ControlCharacter)),
    ];

    for (text, expected) in cases {
        // Act
        let taken = BreakpointExpression::new(ExpressionKind::IsTrue, text.clone());

        // Assert
        assert_eq!(taken.as_ref().err(), expected.as_ref(), "text: {text:?}");
        assert!(expected.is_some() || taken.is_ok_and(|expression| expression.text() == text && expression.kind() == ExpressionKind::IsTrue));
    }
}
