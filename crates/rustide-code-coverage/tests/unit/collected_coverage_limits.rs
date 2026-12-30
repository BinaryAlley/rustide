//! Unit tests for [`CollectedCoverage`] with numbers that no run of tests gives (COVERAGE-015).

use crate::collected_coverage::tests::{collected, member_on};

/// Covers COVERAGE-005, COVERAGE-015: the hits of several test projects are added up without an overflow, so a line that ran stays one that ran.
#[test]
fn absorb_when_the_hits_are_the_largest_should_keep_the_line_covered() {
    // Arrange
    let mut all = collected("/Shop/Cart.cs", i64::MAX, &[true]);

    // Act
    let outcome = (0..4).try_for_each(|_| all.absorb(collected("/Shop/Cart.cs", i64::MAX, &[true])));

    // Assert
    assert_eq!(outcome, Ok(()));
    let member = member_on(&all, "/Shop/Cart.cs").expect("the member was added");
    assert!(member.lines.get(&3).is_some_and(|hits| *hits > 0));
}
