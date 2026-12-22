//! Integration tests for the details of the Test Explorer (TESTEXP-050, TESTEXP-051 and TESTEXP-053) and for opening the source of a test (TESTEXP-027).

use std::path::PathBuf;

use rustide_commands::CommandOutcome;
use rustide_test_explorer::{TestItem, TestState};
use serde_json::{Value, json};

use crate::test_explorer_shell::{GO_TO_TEST, SCORE_TESTS, TestExplorerShell, click, double_click, press, report_of, sample_tests, selector, text_in};

/// The message of the failed test of these tests, in two lines.
const MESSAGE: &str = "Expected 2 but was 1.\n   at Shop.Tests.Orders.ScoreTests.Counts(Int32 points)";

/// Returns the shell with the sample tests, all unfolded: one case of `Counts` failed after 4.7 s, `Starts_at_zero` passed after 300 ms, and the others did
/// not run.
///
/// # Panics
///
/// Panics when the shell cannot be set up, which makes the test fail.
#[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test that needs it")]
fn shell_with_results() -> TestExplorerShell {
    let tests = sample_tests();
    let shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    shell.report(vec![
        report_of(&tests, "Counts(points: 2)", TestState::Failed, 4_700_000, Some(MESSAGE)),
        report_of(&tests, "Starts_at_zero", TestState::Passed, 300_000, None),
    ]);
    shell
}

/// Returns the details, as the window's state has them.
fn details(shell: &TestExplorerShell) -> Value {
    shell.window_state("details")
}

/// Returns the document that is open at the first line of the method `Counts`, as [`TestExplorerShell::active_document`] gives it.
fn at_counts() -> (PathBuf, usize) {
    (PathBuf::from(SCORE_TESTS), 21)
}

/// Covers TESTEXP-050: with no row selected, or several, the details are empty but for the buttons Run and Debug, of which Debug does nothing yet.
#[test]
fn window_state_when_no_row_or_several_rows_are_selected_should_have_empty_details_with_run_and_debug() {
    // Arrange
    let shell = shell_with_results();

    // Act
    let nothing_selected = details(&shell);
    shell.select("Starts_at_zero", "only");
    shell.select("Counts(points: 2)", "toggle");
    let two_selected = details(&shell);

    // Assert
    for (case, shown) in [("nothing", nothing_selected), ("two rows", two_selected)] {
        assert_eq!(shown.get("kind"), Some(&json!("empty")), "{case}");
        let buttons: Vec<(String, String, Value)> = shown
            .get("toolbar")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter(|control| control.get("command").is_some())
            .map(|control| (text_in(control, "command"), text_in(control, "text"), control.get("isImplemented").cloned().unwrap_or_default()))
            .collect();
        let expected =
            [("test.run", "Run", true), ("test.debug", "Debug", false)].map(|(command, text, is_built)| (command.to_owned(), text.to_owned(), json!(is_built)));
        assert_eq!(buttons, expected, "{case}");
    }
}

/// Covers TESTEXP-050 and TESTEXP-051: the details of a test follow the selection at once and show its full name, its state, its source, its duration and its
/// whole message.
#[test]
fn window_state_when_a_test_is_selected_should_show_its_name_source_duration_and_message() {
    // Arrange
    let shell = shell_with_results();

    // Act
    shell.select("Counts(points: 2)", "only");
    let failed = details(&shell);
    shell.select("Adds_the_price", "only");
    let not_run = details(&shell);

    // Assert
    assert_eq!(text_in(&failed, "kind"), "test");
    assert_eq!(text_in(&failed, "heading"), "Test Detail Summary");
    assert_eq!(text_in(&failed, "name"), "Shop.Tests.Orders.ScoreTests.Counts");
    assert_eq!((text_in(&failed, "state"), failed.get("isOutdated")), ("failed".to_owned(), Some(&json!(false))));
    assert_eq!(failed.pointer("/source/file"), Some(&json!("ScoreTests.cs")));
    assert_eq!(failed.pointer("/source/line"), Some(&json!(22)));
    assert_eq!(failed.pointer("/source/text"), Some(&json!("line 22")));
    assert_eq!(text_in(&failed, "duration"), "4.7 sec");
    assert_eq!(text_in(&failed, "message"), MESSAGE);
    assert_eq!(text_in(&not_run, "name"), "Shop.Tests.Orders.CartTests.Adds_the_price");
    assert_eq!((text_in(&not_run, "state"), not_run.get("duration"), not_run.get("message")), ("notRun".to_owned(), Some(&Value::Null), Some(&Value::Null)));
}

/// Covers TESTEXP-051: a test whose source is not known has no source line.
#[test]
fn window_state_when_the_source_of_the_selected_test_is_not_known_should_show_no_source() {
    // Arrange
    let tests: Vec<TestItem> = sample_tests().into_iter().map(|test| TestItem { source: None, ..test }).collect();
    let shell = TestExplorerShell::with_tests(tests).expect("the shell can be set up");
    shell.run("test.expand-all", &[]);

    // Act
    shell.select("Starts_at_zero", "only");

    // Assert
    assert_eq!(details(&shell).get("source"), Some(&Value::Null));
    assert!(matches!(shell.run(GO_TO_TEST, &[]), CommandOutcome::Failed { .. }));
}

/// Covers TESTEXP-053: the details of a group show its name without the number, the number of its tests, the durations of its tests together, and one line
/// for each state that occurs, in the order Failed, Not Run, Passed, Skipped.
#[test]
fn window_state_when_a_group_is_selected_should_show_its_tests_its_duration_and_its_outcomes() {
    // Arrange
    let shell = shell_with_results();

    // Act
    shell.select("ScoreTests (3)", "only");
    let class = details(&shell);
    shell.select("CartTests (2)", "only");
    let without_results = details(&shell);

    // Assert
    assert_eq!((text_in(&class, "kind"), text_in(&class, "heading")), ("group".to_owned(), "Group Summary".to_owned()));
    assert_eq!((text_in(&class, "name"), class.get("testCount")), ("ScoreTests".to_owned(), Some(&json!(3))));
    assert_eq!(text_in(&class, "duration"), "5.0 sec");
    let outcomes: Vec<(String, String)> =
        class.get("outcomes").and_then(Value::as_array).into_iter().flatten().map(|line| (text_in(line, "state"), text_in(line, "text"))).collect();
    let expected = [("failed", "1 Failed"), ("notRun", "1 Not Run"), ("passed", "1 Passed")].map(|(state, text)| (state.to_owned(), text.to_owned()));
    assert_eq!(outcomes, expected);
    assert_eq!((text_in(&without_results, "name"), without_results.get("duration")), ("CartTests".to_owned(), Some(&Value::Null)));
    assert_eq!(without_results.pointer("/outcomes/0/text"), Some(&json!("2 Not Run")));
}

/// Covers TESTEXP-027: Go To Test opens the source of the selected test, or of the row it is given, with the caret on the method's line.
#[test]
fn go_to_test_when_a_test_is_named_or_selected_should_open_its_source_at_the_line_of_the_method() {
    // Arrange
    let shell = shell_with_results();
    let nothing_open = shell.active_document();

    // Act
    let by_row = (shell.run_on(GO_TO_TEST, "Counts(points: 1)"), shell.active_document());
    shell.select("Starts_at_zero", "only");
    let by_selection = (shell.run(GO_TO_TEST, &[]), shell.active_document());

    // Assert
    assert_eq!(nothing_open, None);
    assert_eq!(by_row, (CommandOutcome::Completed, Some(at_counts())));
    assert_eq!(by_selection, (CommandOutcome::Completed, Some((PathBuf::from(SCORE_TESTS), 39))));
}

/// Covers TESTEXP-027, TESTEXP-060 and AGENTS.md rule 30: Go To Test cannot run for a group, for several rows or for none, and says why when it is asked to.
#[test]
fn go_to_test_when_the_row_is_a_group_should_fail_and_open_nothing() {
    // Arrange
    let shell = shell_with_results();
    let is_enabled = |asked: &TestExplorerShell| asked.is_enabled(GO_TO_TEST);

    // Act
    let nothing_selected = is_enabled(&shell);
    shell.select("Starts_at_zero", "only");
    let test_selected = is_enabled(&shell);
    shell.select("ScoreTests (3)", "only");
    let group_selected = is_enabled(&shell);
    let on_a_group = shell.run_on(GO_TO_TEST, "ScoreTests (3)");

    // Assert
    assert_eq!((nothing_selected, test_selected, group_selected), (false, true, false));
    assert!(matches!(&on_a_group, CommandOutcome::Failed { message } if message.contains("ScoreTests")), "{on_a_group:?}");
    assert_eq!(shell.active_document(), None);
}

/// Covers TESTEXP-027 and TESTEXP-051: a double click on a test, Enter and F12 open its source, and so does the link in the details.
#[test]
fn double_click_when_the_row_is_a_test_should_open_its_source() {
    // Arrange
    let mut shell = shell_with_results();
    let mut window = shell.open_window();

    // Act
    double_click(&mut window, shell.row_of("Counts(points: 2)"));
    let after_the_double_click = (shell.active_document(), shell.selected());
    click(&mut window, shell.row_of("Starts_at_zero"));
    press(&mut window, "f12");
    let after_f12 = shell.active_document();
    click(&mut window, shell.row_of("Counts(points: 1)"));
    press(&mut window, "enter");
    let after_enter = shell.active_document();
    click(&mut window, shell.row_of("Starts_at_zero"));
    click(&mut window, selector("test-explorer-details-source".to_owned()));
    let after_the_link = shell.active_document();

    // Assert
    assert_eq!(after_the_double_click, (Some(at_counts()), vec!["Counts(points: 2)".to_owned()]));
    assert_eq!(after_f12, Some((PathBuf::from(SCORE_TESTS), 39)));
    assert_eq!(after_enter, Some(at_counts()));
    assert_eq!(after_the_link, Some((PathBuf::from(SCORE_TESTS), 39)));
}
