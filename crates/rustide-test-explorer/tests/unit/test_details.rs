//! Unit tests for the texts of [`TestDetails`].

use std::path::Path;

use rustide_user_interface::RowExpansion;

use super::{file_name, group_name, line_text, outcomes};
use crate::{
    TestState,
    test_rows::{RowKind, TestRow},
};

/// Returns the row of a group named `name` whose tests are in the states `counts` says, in the order failed, skipped, passed and not run.
fn group_row(name: &str, counts: [usize; 4]) -> TestRow {
    let test_count = counts.iter().sum();
    TestRow {
        key: 1,
        kind: RowKind::Class,
        level: 2,
        name: format!("{name} ({test_count})"),
        expansion: RowExpansion::Expanded,
        test_count,
        counts,
        state: TestState::NotRun,
        progress: None,
        is_outdated: false,
        duration_microseconds: None,
        texts: None,
        test: None,
    }
}

/// Covers TESTEXP-053: the details name a group without its number of tests, also when its own name ends in parentheses.
#[test]
fn group_name_when_the_row_is_a_group_should_leave_out_the_number_of_tests() {
    // Arrange
    let (plain, with_framework) = (group_row("ScoreTests", [0, 0, 1, 2]), group_row("Shop.Tests (net11.0)", [0, 0, 0, 5]));

    // Act
    let names = (group_name(&plain), group_name(&with_framework));

    // Assert
    assert_eq!(names, ("ScoreTests", "Shop.Tests (net11.0)"));
}

/// Covers TESTEXP-053: one line for each state that occurs, in the order of the states' names.
#[test]
fn outcomes_when_some_states_occur_should_list_them_in_the_order_failed_not_run_passed_skipped() {
    // Arrange
    let (all_states, two_states) = (group_row("ScoreTests", [1, 2, 3, 4]), group_row("CartTests", [0, 0, 7, 6]));

    // Act
    let lines = (outcomes(&all_states), outcomes(&two_states), outcomes(&group_row("Empty", [0, 0, 0, 0])));

    // Assert
    let expected_all = [(TestState::Failed, "1 Failed"), (TestState::NotRun, "4 Not Run"), (TestState::Passed, "3 Passed"), (TestState::Skipped, "2 Skipped")];
    assert_eq!(lines.0, expected_all.map(|(state, text)| (state, text.to_owned())));
    assert_eq!(lines.1, [(TestState::NotRun, "6 Not Run".to_owned()), (TestState::Passed, "7 Passed".to_owned())]);
    assert_eq!(lines.2, Vec::new());
}

/// Covers TESTEXP-051: the source is written as the file's name without its folder and the word line with the number.
#[test]
fn file_name_when_the_path_has_folders_should_return_the_name_of_the_file() {
    // Act
    let texts = (file_name(Path::new("/shop/Shop.Tests/ScoreTests.cs")), file_name(Path::new("/")), line_text(22));

    // Assert
    assert_eq!(texts, ("ScoreTests.cs".to_owned(), "/".to_owned(), "line 22".to_owned()));
}
