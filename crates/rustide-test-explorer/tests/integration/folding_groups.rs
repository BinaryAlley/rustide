//! Integration tests for folding and unfolding the groups of the Test Explorer's list (TESTEXP-026, TESTEXP-027 and TESTEXP-002).

use rustide_commands::CommandOutcome;
use serde_json::json;

use crate::test_explorer_shell::{
    COLLAPSE, COLLAPSE_ALL, EXPAND, EXPAND_ALL, SAMPLE_ROWS, TestExplorerShell, click, double_click, press, sample_tests, selector,
};

/// The rows with only the project unfolded.
const PROJECT_ROWS: [&str; 2] = ["Shop.Tests (5)", "Shop.Tests.Orders (5)"];

/// The rows with the class `ScoreTests` folded and everything else unfolded.
const ROWS_WITHOUT_SCORE_TESTS: [&str; 6] = ["Shop.Tests (5)", "Shop.Tests.Orders (5)", "CartTests (2)", "Adds_the_price", "Removes_an_item", "ScoreTests (3)"];

/// Returns the names of all sample rows.
fn all_rows() -> Vec<String> {
    SAMPLE_ROWS.map(|(_, name)| name.to_owned()).to_vec()
}

/// Covers TESTEXP-026: Expand unfolds a group with all groups in it, or the group alone when `deep` is `false`, and Collapse folds in the same two ways.
#[test]
fn expand_when_given_a_row_should_unfold_the_group_alone_or_with_all_groups_in_it() {
    // Arrange
    let shell = TestExplorerShell::with_tests(sample_tests()).expect("the shell can be set up");
    let project = shell.key_of("Shop.Tests (5)");
    shell.run(COLLAPSE_ALL, &[]);

    // Act
    let alone = (shell.run(EXPAND, &[("row", &project), ("deep", "false")]), shell.names());
    let deep = (shell.run(EXPAND, &[("row", &project)]), shell.names());
    let class_folded = (shell.run_on(COLLAPSE, "ScoreTests (3)"), shell.names());
    let folded_alone = (shell.run(COLLAPSE, &[("row", &project), ("deep", "false")]), shell.names());
    let unfolded_alone = (shell.run(EXPAND, &[("row", &project), ("deep", "false")]), shell.names());
    let folded_deep = (shell.run(COLLAPSE, &[("row", &project), ("deep", "true")]), shell.names());
    shell.run(EXPAND, &[("row", &project), ("deep", "false")]);

    // Assert
    assert_eq!(alone, (CommandOutcome::Completed, PROJECT_ROWS.map(str::to_owned).to_vec()));
    assert_eq!(deep, (CommandOutcome::Completed, all_rows()));
    assert_eq!(class_folded, (CommandOutcome::Completed, ROWS_WITHOUT_SCORE_TESTS.map(str::to_owned).to_vec()));
    assert_eq!(folded_alone, (CommandOutcome::Completed, vec!["Shop.Tests (5)".to_owned()]));
    assert_eq!(unfolded_alone.1, ROWS_WITHOUT_SCORE_TESTS, "the groups in it are as they were");
    assert_eq!(folded_deep, (CommandOutcome::Completed, vec!["Shop.Tests (5)".to_owned()]));
    assert_eq!(shell.names(), PROJECT_ROWS, "the groups in it were folded with it");
}

/// Covers TESTEXP-026: without a row, Expand and Collapse act on the selected groups, and say so when none is selected.
#[test]
fn expand_when_given_no_row_should_act_on_the_selected_groups() {
    // Arrange
    let shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");

    // Act
    let nothing_selected = shell.run(COLLAPSE, &[]);
    shell.select("Adds_the_price", "only");
    let only_a_test = shell.run(COLLAPSE, &[]);
    shell.select("ScoreTests (3)", "toggle");
    let with_a_group = (shell.run(COLLAPSE, &[]), shell.names());
    let wrong_depth = shell.run(EXPAND, &[("deep", "very")]);

    // Assert
    assert!(matches!(nothing_selected, CommandOutcome::Failed { .. }), "{nothing_selected:?}");
    assert!(matches!(only_a_test, CommandOutcome::Failed { .. }), "{only_a_test:?}");
    assert_eq!(with_a_group, (CommandOutcome::Completed, ROWS_WITHOUT_SCORE_TESTS.map(str::to_owned).to_vec()));
    assert!(matches!(&wrong_depth, CommandOutcome::Failed { message } if message.contains("very")), "{wrong_depth:?}");
}

/// Covers TESTEXP-002: Expand All and Collapse All unfold and fold every group, and can run only while there are tests.
#[test]
fn expand_all_when_run_should_unfold_every_group_and_collapse_all_should_fold_them() {
    // Arrange
    let mut shell = TestExplorerShell::new().expect("the shell can be set up");
    shell.open_solution();
    let enabled = |asked: &TestExplorerShell| [EXPAND_ALL, COLLAPSE_ALL].map(|command| asked.is_enabled(command));
    let without_tests = (enabled(&shell), shell.control(EXPAND_ALL).get("isEnabled").cloned());
    shell.find(sample_tests());

    // Act
    let unfolded = (shell.run(EXPAND_ALL, &[]), shell.names());
    let folded = (shell.run(COLLAPSE_ALL, &[]), shell.names());

    // Assert
    assert_eq!(without_tests, ([false, false], Some(json!(false))));
    assert_eq!(enabled(&shell), [true, true]);
    assert_eq!(unfolded, (CommandOutcome::Completed, all_rows()));
    assert_eq!(folded, (CommandOutcome::Completed, vec!["Shop.Tests (5)".to_owned()]));
}

/// Covers TESTEXP-020 and TESTEXP-027: a click on the arrow of a group and a double click on the group fold or unfold it alone. The arrow selects nothing.
#[test]
fn click_when_the_arrow_of_a_group_is_clicked_should_fold_or_unfold_the_group_alone() {
    // Arrange
    let mut shell = TestExplorerShell::with_tests(sample_tests()).expect("the shell can be set up");
    shell.run(COLLAPSE_ALL, &[]);
    let mut window = shell.open_window();

    // Act
    click(&mut window, selector("test-explorer-row-0-fold".to_owned()));
    let after_the_arrow = (shell.names(), shell.selected());
    double_click(&mut window, shell.row_of("Shop.Tests.Orders (5)"));
    let after_the_double_click = shell.names();
    double_click(&mut window, shell.row_of("Shop.Tests (5)"));
    let after_the_second = shell.names();

    // Assert
    assert_eq!(after_the_arrow, (PROJECT_ROWS.map(str::to_owned).to_vec(), Vec::new()));
    assert_eq!(after_the_double_click, ["Shop.Tests (5)", "Shop.Tests.Orders (5)", "CartTests (2)", "ScoreTests (3)"]);
    assert_eq!(after_the_second, ["Shop.Tests (5)"]);
}

/// Covers TESTEXP-026: Ctrl+Right Arrow unfolds the selected group with all groups in it and Ctrl+Left Arrow folds it so; the plain keys do it for the group
/// alone, and Enter folds or unfolds it too.
#[test]
fn key_down_when_a_group_is_selected_should_fold_and_unfold_it_with_the_arrow_keys() {
    // Arrange
    let mut shell = TestExplorerShell::with_tests(sample_tests()).expect("the shell can be set up");
    shell.run(COLLAPSE_ALL, &[]);
    let mut window = shell.open_window();
    click(&mut window, shell.row_of("Shop.Tests (5)"));

    // Act
    press(&mut window, "right");
    let right = shell.names();
    press(&mut window, "ctrl-right");
    let control_right = shell.names();
    press(&mut window, "ctrl-left");
    press(&mut window, "enter");
    let control_left_and_enter = shell.names();
    press(&mut window, "left");
    let left = shell.names();

    // Assert
    assert_eq!(right, PROJECT_ROWS);
    assert_eq!(control_right, all_rows());
    assert_eq!(control_left_and_enter, PROJECT_ROWS, "all groups in it were folded, and Enter unfolded it alone");
    assert_eq!(left, ["Shop.Tests (5)"]);
    assert_eq!(shell.selected(), ["Shop.Tests (5)"], "the group stays selected");
}
