//! Unit tests for [`ScrollDirection`].

use super::ScrollDirection;

/// Covers SCROLLBAR-010: back is counted down, onward up, however large the number is.
#[test]
fn of_count_when_called_should_count_the_way_of_the_direction() {
    let cases = [(0, 0, 0), (3, -3, 3), (usize::MAX, -isize::MAX, isize::MAX)];
    for (count, back, onward) in cases {
        // Act
        let counted = [ScrollDirection::Back, ScrollDirection::Onward].map(|direction| direction.of_count(count));

        // Assert
        assert_eq!(counted, [back, onward], "{count}");
    }
}

/// Covers SCROLLBAR-010: a distance is multiplied with what has the sign of the direction.
#[test]
fn sign_when_called_should_be_negative_only_for_back() {
    assert!(ScrollDirection::Back.sign() < 0.0 && ScrollDirection::Onward.sign() > 0.0);
}
