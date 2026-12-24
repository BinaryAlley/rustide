//! Unit tests for [`HitCondition`].

use crate::{BreakpointSettingsError, HitComparison, HitCondition};

/// Covers BREAKPOINT-081: the present hit is one of those that are counted.
#[test]
fn holds_at_when_the_hits_are_counted_should_compare_their_number() {
    // Arrange
    let cases = [(HitComparison::Equal, vec![3]), (HitComparison::MultipleOf, vec![3, 6]), (HitComparison::AtLeast, vec![3, 4, 5, 6, 7])];

    for (comparison, expected) in cases {
        let condition = HitCondition::new(comparison, 3).expect("three is a number of hits");

        // Act
        let holding: Vec<u64> = (1..=7).filter(|hits| condition.holds_at(*hits)).collect();

        // Assert
        assert_eq!(holding, expected, "comparison: {comparison:?}");
    }
}

/// Covers BREAKPOINT-080.
#[test]
fn new_when_the_number_is_zero_should_refuse_it() {
    // Act
    let taken = HitCondition::new(HitComparison::AtLeast, 0);

    // Assert
    assert_eq!(taken, Err(BreakpointSettingsError::NoHits));
}
