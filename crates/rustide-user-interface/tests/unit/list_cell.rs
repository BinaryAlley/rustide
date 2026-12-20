//! Unit tests for [`ListCell`].

use crate::ListCell;

/// Covers FINDFILES-033: what cannot be filled is left out, such as a match behind the place where a long text is cut off, or a part of a character.
#[test]
fn with_matches_when_a_match_is_not_in_the_text_should_leave_it_out() {
    // Act
    let cell = ListCell::text("déjà vu").with_matches([0..1, 2..3, 3..3, 7..9, 8..20]);

    // Assert
    assert_eq!(cell.matches(), [0..1, 7..9]);
}

/// Covers FINDFILES-036: a part of the text has what of the matches is in it, at its own offsets.
#[test]
fn part_when_matches_reach_out_of_it_should_have_only_what_is_inside() {
    // Arrange
    let cell = ListCell::long_text("int Total = Total;").with_matches([0..3, 4..9, 12..17]);

    // Act
    let part = cell.part(6..14);

    // Assert
    assert_eq!((part.shown_text().as_ref(), part.matches()), ("tal = To", &[0..3, 6..8][..]));
}
