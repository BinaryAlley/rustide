//! Unit tests for [`RunTally`].

use super::RunTally;

/// Covers TESTEXP-004: the tests that have finished are those that passed, failed or were skipped.
#[test]
fn finished_count_when_tests_ended_in_each_way_should_add_them_up() {
    // Arrange
    let tally = RunTally { number: 3, is_ended: false, test_count: 9, passed_count: 4, failed_count: 2, skipped_count: 1 };

    // Act
    let finished = tally.finished_count();

    // Assert
    assert_eq!(finished, 7);
    assert_eq!(RunTally::default().finished_count(), 0);
}
