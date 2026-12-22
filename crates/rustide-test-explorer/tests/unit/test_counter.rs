//! Unit tests for [`TestCounter`].

use serde_json::json;

use super::TestCounter;
use crate::{TestState, run_tally::RunTally, test_rows::TestRows};

/// Returns rows that only know how many tests are in each state: `failed`, `skipped`, `passed` and `not_run`.
fn rows_with(failed: usize, skipped: usize, passed: usize, not_run: usize) -> TestRows {
    TestRows::new(1, Vec::new(), [failed, skipped, passed, not_run], RunTally::default())
}

/// Covers TESTEXP-040: all tests, the passed and the failed ones are always counted, the skipped ones and those that did not run only while there are any.
#[test]
fn all_when_a_state_has_no_tests_should_leave_out_only_the_counters_of_skipped_and_not_run() {
    // Arrange
    let names = |rows: &TestRows| TestCounter::all(rows).into_iter().map(|counter| (counter.name(), counter.count)).collect::<Vec<_>>();

    // Act
    let (without_tests, with_all_states, only_passed) = (names(&rows_with(0, 0, 0, 0)), names(&rows_with(1, 2, 3, 4)), names(&rows_with(0, 0, 7, 0)));

    // Assert
    assert_eq!(without_tests, [("all", 0), ("passed", 0), ("failed", 0)]);
    assert_eq!(with_all_states, [("all", 10), ("passed", 3), ("failed", 1), ("skipped", 2), ("notRun", 4)]);
    assert_eq!(only_passed, [("all", 7), ("passed", 7), ("failed", 0)]);
}

/// Covers TESTEXP-040: the tooltip says the number and what it counts, and the state gives the number without separators.
#[test]
fn state_when_called_should_give_the_name_the_number_and_the_tooltip() {
    // Arrange
    let all = TestCounter { state: None, count: 31_641 };
    let one_not_run = TestCounter { state: Some(TestState::NotRun), count: 1 };

    // Act
    let states = (all.state(), one_not_run.state());

    // Assert
    assert_eq!(states.0, json!({ "name": "all", "count": 31_641, "text": "31641", "tooltip": "31641 tests" }));
    assert_eq!(states.1, json!({ "name": "notRun", "count": 1, "text": "1", "tooltip": "1 not run test" }));
    assert_eq!(TestCounter { state: Some(TestState::Failed), count: 2 }.tooltip(), "2 failed tests");
}
