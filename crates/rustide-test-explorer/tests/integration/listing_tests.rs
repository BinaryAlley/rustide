//! Integration tests for the rows of the Test Explorer's list and what stands in their columns (TESTEXP-020 to TESTEXP-025 and TESTEXP-112).

use std::path::PathBuf;

use rustide_test_explorer::{
    TestItem, TestReport, TestState,
    fixtures::{TestItemFixture, TestItemOverrides},
};
use rustide_testkit::Override;
use serde_json::{Value, json};

use crate::test_explorer_shell::{EXPAND_ALL, PROJECT, SAMPLE_ROWS, SCORE_TESTS, TestExplorerShell, report_of, sample_tests, test_of, text_in};

/// The message of the failed test of these tests, in two lines.
const MESSAGE: &str = "Expected 3 but was 4.\n   at Shop.Tests.Orders.CartTests.Removes_an_item()";

/// Returns what a run says of the sample tests: one passed after 737 ms, one failed after 4.7 s, one was skipped, and two did not run.
fn sample_reports(tests: &[TestItem]) -> Vec<TestReport> {
    vec![
        report_of(tests, "Adds_the_price", TestState::Passed, 737_000, None),
        report_of(tests, "Removes_an_item", TestState::Failed, 4_700_000, Some(MESSAGE)),
        report_of(tests, "Counts(points: 1)", TestState::Skipped, 0, Some("Not on this system.")),
    ]
}

/// Returns the field `field` of the row named `name`.
fn field_of(shell: &TestExplorerShell, name: &str, field: &str) -> Value {
    shell.row(name).get(field).cloned().unwrap_or_default()
}

/// Covers TESTEXP-020: every group is unfolded when tests are found, so that each test can be seen and named at once.
#[test]
fn find_when_tests_are_found_should_show_every_group_unfolded() {
    // Arrange
    let mut shell = TestExplorerShell::new().expect("the shell can be set up");
    shell.open_solution();

    // Act
    shell.find(sample_tests());

    // Assert
    assert_eq!(shell.shown(), SAMPLE_ROWS.map(|(level, name)| (level, name.to_owned())));
    assert_eq!(field_of(&shell, "Shop.Tests (5)", "expansion"), json!("expanded"));
}

/// Covers TESTEXP-020 and TESTEXP-112: tests are grouped by project, namespace and class, a method with several cases is one more group, groups and tests are
/// sorted by name, a group's name is followed by its number of tests, and each row says what it is.
#[test]
fn tests_state_when_all_groups_are_unfolded_should_list_groups_and_tests_sorted_by_name_with_their_levels() {
    // Arrange
    let shell = TestExplorerShell::with_tests(sample_tests()).expect("the shell can be set up");

    // Act
    shell.run(EXPAND_ALL, &[]);

    // Assert
    assert_eq!(shell.shown(), SAMPLE_ROWS.map(|(level, name)| (level, name.to_owned())));
    let kinds: Vec<String> = shell.rows().iter().map(|row| text_in(row, "kind")).collect();
    assert_eq!(kinds, ["project", "namespace", "class", "test", "test", "class", "method", "test", "test", "test"]);
    let counts: Vec<Value> = shell.rows().iter().map(|row| row.get("testCount").cloned().unwrap_or_default()).collect();
    assert_eq!(counts, [5, 5, 2, 1, 1, 3, 2, 1, 1, 1].map(|count| json!(count)));
    assert_eq!(field_of(&shell, "ScoreTests (3)", "expansion"), json!("expanded"));
    assert_eq!(field_of(&shell, "Starts_at_zero", "expansion"), Value::Null);
}

/// Covers TESTEXP-112: a test's row names the test, its project, its framework and its source; a group's row names none of them.
#[test]
fn tests_state_when_a_row_is_a_test_should_name_the_test_its_project_and_its_source() {
    // Arrange
    let shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");

    // Act
    let test = shell.row("Counts(points: 2)");
    let group = shell.row("Counts (2)");

    // Assert
    assert_eq!(text_in(&test, "fullyQualifiedName"), "Shop.Tests.Orders.ScoreTests.Counts");
    assert_eq!(PathBuf::from(text_in(&test, "project")), PathBuf::from(PROJECT));
    assert_eq!(text_in(&test, "targetFramework"), "net11.0");
    assert_eq!((PathBuf::from(text_in(&test, "file")), test.get("line")), (PathBuf::from(SCORE_TESTS), Some(&json!(22))));
    for field in ["fullyQualifiedName", "project", "targetFramework", "file", "line"] {
        assert_eq!(group.get(field), Some(&Value::Null), "{field}");
    }
}

/// Covers TESTEXP-022, TESTEXP-023, TESTEXP-024 and TESTEXP-112: each test shows its state, its duration and the first line of its message, and a group shows
/// the state that comes first among failed, skipped, passed and not run, and the durations of its tests together.
#[test]
fn report_when_results_arrive_should_show_state_duration_and_message_of_tests_and_groups() {
    // Arrange
    let tests = sample_tests();
    let shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");

    // Act
    shell.report(sample_reports(&tests));

    // Assert
    let states: Vec<(String, Value)> = shell.fields("state");
    let expected_states = [
        ("Shop.Tests (5)", "failed"),
        ("Shop.Tests.Orders (5)", "failed"),
        ("CartTests (2)", "failed"),
        ("Adds_the_price", "passed"),
        ("Removes_an_item", "failed"),
        ("ScoreTests (3)", "skipped"),
        ("Counts (2)", "skipped"),
        ("Counts(points: 1)", "skipped"),
        ("Counts(points: 2)", "notRun"),
        ("Starts_at_zero", "notRun"),
    ];
    assert_eq!(states, expected_states.map(|(name, state)| (name.to_owned(), json!(state))));
    assert_eq!(field_of(&shell, "Adds_the_price", "duration"), json!("737 ms"));
    assert_eq!(field_of(&shell, "Removes_an_item", "duration"), json!("4.7 sec"));
    assert_eq!(field_of(&shell, "CartTests (2)", "duration"), json!("5.4 sec"));
    assert_eq!(field_of(&shell, "Counts(points: 1)", "duration"), json!("< 1 ms"));
    assert_eq!(field_of(&shell, "Starts_at_zero", "duration"), Value::Null);
    assert_eq!(field_of(&shell, "Removes_an_item", "message"), json!("Expected 3 but was 4."));
    assert_eq!(field_of(&shell, "Counts(points: 1)", "message"), json!("Not on this system."));
    assert_eq!(field_of(&shell, "CartTests (2)", "message"), Value::Null);
}

/// Covers TESTEXP-021 to TESTEXP-023: the columns of the rows on the screen hold the name, the duration and the first line of the message, and a group's
/// message is empty.
#[test]
fn window_state_when_the_window_is_shown_should_have_the_text_of_each_column_of_the_rows_on_the_screen() {
    // Arrange
    let tests = sample_tests();
    let mut shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    shell.report(sample_reports(&tests));
    let rows_before_it_is_shown = shell.window_state("rows");

    // Act
    let _window = shell.open_window();

    // Assert
    assert_eq!(rows_before_it_is_shown, json!([]));
    assert_eq!(shell.cells("test"), SAMPLE_ROWS.map(|(_, name)| name));
    assert_eq!(shell.cells("duration"), ["5.4 sec", "5.4 sec", "5.4 sec", "737 ms", "4.7 sec", "< 1 ms", "< 1 ms", "< 1 ms", "", ""]);
    assert_eq!(shell.cells("message"), ["", "", "", "", "Expected 3 but was 4.", "", "", "Not on this system.", "", ""]);
}

/// Covers TESTEXP-021: the column Traits holds the traits of a test, each as its name and its value.
#[test]
fn window_state_when_a_test_has_traits_should_show_them_in_their_column() {
    // Arrange
    let mut fixture = TestItemFixture::default();
    let plain = test_of(&mut fixture, "CartTests", "Adds_the_price", "Adds_the_price", 12);
    let with_traits = TestItem {
        traits: vec![("Category".to_owned(), "Slow".to_owned()), ("Owner".to_owned(), "Ana".to_owned())],
        ..test_of(&mut fixture, "CartTests", "Removes_an_item", "Removes_an_item", 30)
    };
    let mut shell = TestExplorerShell::with_tests(vec![plain, with_traits]).expect("the shell can be set up");
    shell.run(EXPAND_ALL, &[]);

    // Act
    let _window = shell.open_window();

    // Assert
    assert_eq!(shell.cells("traits"), ["", "", "", "", "Category: Slow, Owner: Ana"]);
}

/// Covers TESTEXP-024 and TESTEXP-025: an outdated result keeps its state, and a group is outdated only when every result in it is.
#[test]
fn report_when_results_are_outdated_should_mark_them_and_the_groups_that_have_no_other() {
    // Arrange
    let tests = sample_tests();
    let shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    let outdated = |name: &str, state: TestState| TestReport { is_outdated: true, ..report_of(&tests, name, state, 1_000, None) };

    // Act
    shell.report(vec![
        outdated("Adds_the_price", TestState::Passed),
        outdated("Counts(points: 1)", TestState::Failed),
        report_of(&tests, "Counts(points: 2)", TestState::Passed, 1_000, None),
    ]);

    // Assert
    let marks = shell.fields("isOutdated");
    let expected = [
        ("Shop.Tests (5)", false),
        ("Shop.Tests.Orders (5)", false),
        ("CartTests (2)", true),
        ("Adds_the_price", true),
        ("Removes_an_item", false),
        ("ScoreTests (3)", false),
        ("Counts (2)", false),
        ("Counts(points: 1)", true),
        ("Counts(points: 2)", false),
        ("Starts_at_zero", false),
    ];
    assert_eq!(marks, expected.map(|(name, is_outdated)| (name.to_owned(), json!(is_outdated))));
    assert_eq!(field_of(&shell, "Counts(points: 1)", "state"), json!("failed"));
}

/// Covers TESTEXP-020: a project that is built for several frameworks is one group for each of them, named with the framework.
#[test]
fn find_when_a_project_has_several_frameworks_should_show_one_group_for_each() {
    // Arrange
    let mut fixture = TestItemFixture::default();
    let test_for = |items: &mut TestItemFixture, framework: &str| {
        items.create_with(TestItemOverrides {
            project_path: Override::Fixed(PathBuf::from(PROJECT)),
            target_framework: Override::Fixed(framework.to_owned()),
            namespace_name: Override::Fixed(None),
            class_name: Override::Fixed(Some("CartTests".to_owned())),
            method_name: Override::Fixed(Some("Adds_the_price".to_owned())),
            name: Override::Fixed("Adds_the_price".to_owned()),
            ..TestItemOverrides::default()
        })
    };
    let tests = vec![test_for(&mut fixture, "net11.0"), test_for(&mut fixture, "net10.0")];

    // Act
    let shell = TestExplorerShell::with_tests(tests).expect("the shell can be set up");

    // Assert
    let projects: Vec<String> = shell.shown().into_iter().filter(|(level, _)| *level == 0).map(|(_, name)| name).collect();
    assert_eq!(projects, ["Shop.Tests (net10.0) (1)", "Shop.Tests (net11.0) (1)"]);
}

/// Covers TESTEXP-010 and TESTEXP-026: when the tests are found again, a test that is still there keeps its result, the groups stay as they were folded, and a
/// test that is gone is not listed any more.
#[test]
fn find_when_tests_are_found_again_should_keep_results_and_folding_and_drop_what_is_gone() {
    // Arrange
    let tests = sample_tests();
    let shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    shell.report(sample_reports(&tests));
    let found_again: Vec<TestItem> = tests.iter().filter(|test| test.name != "Starts_at_zero").cloned().collect();

    // Act
    shell.find(found_again);

    // Assert
    let names = shell.names();
    assert_eq!(names.len(), SAMPLE_ROWS.len() - 1, "{names:?}");
    assert!(!names.iter().any(|name| name == "Starts_at_zero"), "{names:?}");
    assert!(names.iter().any(|name| name == "ScoreTests (2)"), "{names:?}");
    assert_eq!(field_of(&shell, "Removes_an_item", "state"), json!("failed"));
    assert_eq!(field_of(&shell, "Adds_the_price", "duration"), json!("737 ms"));
}
