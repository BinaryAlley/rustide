//! Unit tests for [`equal_pairs`].

use crate::shortest_changes::{MOST_CHANGES, equal_pairs};

#[test]
fn equal_pairs_when_one_side_is_empty_should_return_none() {
    for (left, right) in [(&[][..], &[][..]), (&[1, 2], &[]), (&[], &[1])] {
        // Act
        let pairs = equal_pairs(left, right);

        // Assert
        assert_eq!(pairs, [], "{left:?}, {right:?}");
    }
}

/// Around the number of changes that are looked at together the result goes on being a right one: each element once, in order, and equal to its partner.
#[test]
fn equal_pairs_when_there_are_about_as_many_changes_as_are_looked_at_together_should_go_on() {
    for changes in [MOST_CHANGES - 1, MOST_CHANGES, MOST_CHANGES + 1, 3 * MOST_CHANGES] {
        // Arrange: before each element that both sides have there is one that only the left one has.
        let left: Vec<usize> = (0..changes).flat_map(|number| [usize::MAX, number]).collect();
        let right: Vec<usize> = (0..changes).collect();

        // Act
        let pairs = equal_pairs(&left, &right);

        // Assert
        assert!(pairs.is_sorted_by(|one, other| one.0 < other.0 && one.1 < other.1), "{changes}");
        assert!(pairs.iter().all(|(one, other)| left.get(*one) == right.get(*other)), "{changes}");
        assert_eq!(pairs.len(), changes, "{changes}");
    }
}
