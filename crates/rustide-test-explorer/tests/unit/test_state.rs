//! Unit tests for [`TestState`].

use std::collections::HashSet;

use crate::TestState;

/// Covers TESTEXP-024: a group shows the first state that occurs in the order failed, skipped, passed, not run.
#[test]
fn all_when_read_should_list_the_states_in_the_order_a_group_takes_them() {
    // Arrange
    let mut sorted = TestState::ALL;

    // Act
    sorted.sort_unstable();

    // Assert
    assert_eq!(TestState::ALL, [TestState::Failed, TestState::Skipped, TestState::Passed, TestState::NotRun]);
    assert_eq!(sorted, TestState::ALL);
    let places: Vec<usize> = TestState::ALL.iter().map(|state| state.place()).collect();
    assert_eq!(places, [0, 1, 2, 3]);
}

/// Covers TESTEXP-024 and TESTEXP-112: each state has its own name, label and icon, and an outdated result has the outline of its icon. A test that is not
/// run has an outline already.
#[test]
fn icon_when_the_result_is_outdated_should_be_another_one_except_for_not_run() {
    // Arrange
    let states = TestState::ALL;

    // Act
    let names: HashSet<&str> = states.iter().map(|state| state.name()).collect();
    let labels: HashSet<&str> = states.iter().map(|state| state.label()).collect();
    let icons: HashSet<&str> = states.iter().flat_map(|state| [state.icon(false), state.icon(true)]).collect();

    // Assert
    assert_eq!((names.len(), labels.len()), (4, 4));
    assert_eq!(icons.len(), 7);
    assert_eq!(TestState::NotRun.icon(false), TestState::NotRun.icon(true));
    for state in [TestState::Failed, TestState::Skipped, TestState::Passed] {
        assert_ne!(state.icon(false), state.icon(true), "{state:?}");
    }
}
