//! Unit tests for [`equal_pairs`].

use std::cell::Cell;

use proptest::prelude::*;

use crate::shortest_changes::{MOST_CHANGES, equal_pairs, equal_pairs_from_both_ends, equal_pairs_until};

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

/// Covers COMPARE-006: once it is stopped in the middle of its work, it asks hardly more often and gives the pairs it has.
#[test]
fn equal_pairs_until_when_stopped_should_end_soon() {
    // Arrange: every second element differs, which is much work.
    let left: Vec<usize> = (0..20_000).flat_map(|number| [usize::MAX, number]).collect();
    let right: Vec<usize> = (0..20_000).flat_map(|number| [usize::MAX - 1, number]).collect();
    let asked = Cell::new(0_usize);
    let is_stopped = || {
        asked.set(asked.get() + 1);
        asked.get() >= 1_000
    };

    // Act
    let pairs = equal_pairs_until(&left, &right, is_stopped);

    // Assert
    assert!(asked.get() <= 1_010, "asked {} times", asked.get());
    assert!(!pairs.is_empty() && pairs.len() < 10_000, "{} pairs", pairs.len());
    assert!(pairs.iter().all(|(one, other)| left.get(*one) == right.get(*other)));
}

/// Covers COMPARE-006.
#[test]
fn equal_pairs_from_both_ends_when_stopped_should_return_none() {
    // Act
    let pairs = equal_pairs_from_both_ends(&[1, 2, 3], &[1, 3], || true);

    // Assert
    assert_eq!(pairs, []);
}

/// Covers COMPARE-007: around the length up to which both ends are looked from, no pair is lost.
#[test]
fn equal_pairs_from_both_ends_when_sequences_are_about_as_long_as_allowed_should_find_all() {
    for count in [MOST_CHANGES - 1, MOST_CHANGES, MOST_CHANGES + 1] {
        // Arrange: every second element of each side is only there.
        let sequence = |own: usize| (0..count).map(|number| if number % 2 == 0 { number } else { usize::MAX - own }).collect::<Vec<usize>>();

        // Act
        let pairs = equal_pairs_from_both_ends(&sequence(0), &sequence(1), || false);

        // Assert
        assert_eq!(pairs, (0..count).step_by(2).map(|index| (index, index)).collect::<Vec<_>>(), "{count}");
    }
}

proptest! {
    /// Covers COMPARE-007: looking from both ends finds as many pairs as looking from one, and right ones.
    #[test]
    fn equal_pairs_from_both_ends_when_given_any_sequences_should_find_as_many_pairs(
        left in prop::collection::vec(0_usize..5, 0..40), right in prop::collection::vec(0_usize..5, 0..40),
    ) {
        // Act
        let pairs = equal_pairs_from_both_ends(&left, &right, || false);

        // Assert
        prop_assert!(pairs.is_sorted_by(|one, other| one.0 < other.0 && one.1 < other.1), "{:?}", pairs);
        prop_assert!(pairs.iter().all(|(one, other)| left.get(*one) == right.get(*other)), "{:?}", pairs);
        prop_assert_eq!(pairs.len(), equal_pairs(&left, &right).len());
    }
}
