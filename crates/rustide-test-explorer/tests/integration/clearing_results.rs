//! Integration tests for clearing test results (TESTEXP-030 and TESTEXP-071) and for the counters of the toolbar (TESTEXP-040).

use rustide_commands::CommandOutcome;
use rustide_test_explorer::{TestItem, TestReport, TestState};
use serde_json::{Value, json};

use crate::test_explorer_shell::{TestExplorerShell, click, numbered_tests, press, report_of, sample_tests, text_in};

/// The command that makes the selected tests not run.
const CLEAR_RESULTS: &str = "test.clear-results";

/// The command that makes all tests in view not run.
const CLEAR_ALL_IN_VIEW: &str = "test.clear-all-results-in-view";

/// The command that makes all tests not run.
const CLEAR_ALL: &str = "test.clear-all-results";

/// Returns a result for every sample test: two passed, two failed and one was skipped.
fn reports_for_all(tests: &[TestItem]) -> Vec<TestReport> {
    vec![
        report_of(tests, "Adds_the_price", TestState::Passed, 1_000, None),
        report_of(tests, "Removes_an_item", TestState::Failed, 1_000, Some("Expected 3 but was 4.")),
        report_of(tests, "Counts(points: 1)", TestState::Passed, 1_000, None),
        report_of(tests, "Counts(points: 2)", TestState::Failed, 1_000, Some("Expected 2 but was 1.")),
        report_of(tests, "Starts_at_zero", TestState::Skipped, 0, Some("Not on this system.")),
    ]
}

/// Returns the shell with the sample tests, all unfolded, each with a result.
///
/// # Panics
///
/// Panics when the shell cannot be set up, which makes the test fail.
#[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test that needs it")]
fn shell_with_results() -> TestExplorerShell {
    let tests = sample_tests();
    let shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    shell.report(reports_for_all(&tests));
    shell
}

/// Returns the names of the tests that are not run.
fn not_run(shell: &TestExplorerShell) -> Vec<String> {
    let is_test_not_run = |row: &&Value| text_in(row, "kind") == "test" && text_in(row, "state") == "notRun";
    shell.rows().iter().filter(is_test_not_run).map(|row| text_in(row, "name")).collect()
}

/// Returns the names and the texts of the counters, left to right.
fn counters(shell: &TestExplorerShell) -> Vec<(String, String)> {
    let all = shell.window_state("counters").as_array().cloned().unwrap_or_default();
    all.iter().map(|counter| (text_in(counter, "name"), text_in(counter, "text"))).collect()
}

/// Returns `pairs` of names and texts as [`counters`] gives them.
fn counters_of(pairs: &[(&str, &str)]) -> Vec<(String, String)> {
    pairs.iter().map(|(name, text)| ((*name).to_owned(), (*text).to_owned())).collect()
}

/// Covers TESTEXP-030: Clear Test Results makes the selected tests not run, a group's with all tests in it, and leaves the others as they are.
#[test]
fn clear_results_when_rows_are_selected_should_make_their_tests_not_run() {
    // Arrange
    let shell = shell_with_results();

    // Act
    shell.select("Adds_the_price", "only");
    let one_test = (shell.run(CLEAR_RESULTS, &[]), not_run(&shell));
    shell.select("Counts (2)", "only");
    let one_group = (shell.run(CLEAR_RESULTS, &[]), not_run(&shell));
    let by_row = (shell.run_on(CLEAR_RESULTS, "Starts_at_zero"), not_run(&shell));

    // Assert
    assert_eq!(one_test, (CommandOutcome::Completed, vec!["Adds_the_price".to_owned()]));
    let with_the_cases = ["Adds_the_price", "Counts(points: 1)", "Counts(points: 2)"].map(str::to_owned).to_vec();
    assert_eq!(one_group, (CommandOutcome::Completed, with_the_cases.clone()));
    assert_eq!(by_row, (CommandOutcome::Completed, [with_the_cases, vec!["Starts_at_zero".to_owned()]].concat()));
    assert_eq!(text_in(&shell.row("Removes_an_item"), "state"), "failed");
    assert_eq!(shell.row("Adds_the_price").get("duration"), Some(&Value::Null));
}

/// Covers TESTEXP-030 and AGENTS.md rule 30: without a selected row Clear Test Results says that there is none.
#[test]
fn clear_results_when_nothing_is_selected_should_fail_and_change_nothing() {
    // Arrange
    let shell = shell_with_results();

    // Act
    let outcome = shell.run(CLEAR_RESULTS, &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(not_run(&shell), Vec::<String>::new());
}

/// Covers TESTEXP-030 and TESTEXP-071: Clear All Test Results In View and Clear All Test Results make every test not run, also those in folded groups, and
/// can run only while there are tests.
#[test]
fn clear_all_results_when_run_should_make_every_test_not_run() {
    for command in [CLEAR_ALL_IN_VIEW, CLEAR_ALL] {
        // Arrange
        let shell = shell_with_results();
        shell.run_on("test.collapse", "ScoreTests (3)");
        let empty = TestExplorerShell::new().expect("the shell can be set up");

        // Act
        let outcome = shell.run(command, &[]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        assert_eq!(counters(&shell), counters_of(&[("all", "5"), ("passed", "0"), ("failed", "0"), ("notRun", "5")]), "{command}");
        assert_eq!((shell.is_enabled(command), empty.is_enabled(command)), (true, false), "{command}");
    }
}

/// Covers TESTEXP-030: Del clears the results of the selected rows, and Shift+Del those of all rows.
#[test]
fn key_down_when_delete_is_pressed_should_clear_the_results_of_the_selected_rows() {
    // Arrange
    let mut shell = shell_with_results();
    let mut window = shell.open_window();
    click(&mut window, shell.row_of("Removes_an_item"));

    // Act
    press(&mut window, "delete");
    let after_delete = not_run(&shell);
    press(&mut window, "shift-delete");
    let after_shift_delete = not_run(&shell);

    // Assert
    assert_eq!(after_delete, ["Removes_an_item"]);
    assert_eq!(after_shift_delete.len(), 5, "{after_shift_delete:?}");
}

/// Covers TESTEXP-040: the counters show how many tests there are and how many passed and failed, always, and how many were skipped and did not run only
/// while there are any. The tooltip of each says the number and what it counts.
#[test]
fn window_state_when_results_change_should_count_the_tests_of_each_state() {
    // Arrange
    let tests = sample_tests();
    let shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");

    // Act
    let before = counters(&shell);
    shell.report(reports_for_all(&tests).into_iter().take(2).collect());
    let after_two = counters(&shell);
    shell.report(reports_for_all(&tests));
    let after_all = counters(&shell);
    let tooltips: Vec<String> = ["all", "passed", "failed", "skipped"].iter().map(|name| text_in(&shell.counter(name), "tooltip")).collect();

    // Assert
    assert_eq!(before, counters_of(&[("all", "5"), ("passed", "0"), ("failed", "0"), ("notRun", "5")]));
    assert_eq!(after_two, counters_of(&[("all", "5"), ("passed", "1"), ("failed", "1"), ("notRun", "3")]));
    assert_eq!(after_all, counters_of(&[("all", "5"), ("passed", "2"), ("failed", "2"), ("skipped", "1")]));
    assert_eq!(tooltips, ["5 tests", "2 passed tests", "2 failed tests", "1 skipped test"]);
    assert_eq!(shell.counter("passed").get("count"), Some(&json!(2)));
}

/// Covers TESTEXP-040 and TESTEXP-014: a number is written without separators, and without tests the counters that are always there show 0.
#[test]
fn window_state_when_there_are_many_tests_should_write_their_number_without_separators() {
    // Arrange
    let mut shell = TestExplorerShell::new().expect("the shell can be set up");
    let without_tests = counters(&shell);
    shell.open_solution();

    // Act
    shell.find(numbered_tests(12_345));

    // Assert
    assert_eq!(without_tests, counters_of(&[("all", "0"), ("passed", "0"), ("failed", "0")]));
    assert_eq!(counters(&shell), counters_of(&[("all", "12345"), ("passed", "0"), ("failed", "0"), ("notRun", "12345")]));
}
