//! Integration tests for a list of very many tests: the window shows and tells only what is asked for (TESTEXP-112, AGENTS.md rules 24 and 46).

use rustide_commands::CommandOutcome;
use rustide_user_interface::StatePart;
use serde_json::{Value, json};

use crate::test_explorer_shell::{COLLAPSE_ALL, EXPAND_ALL, SELECT, TestExplorerShell, numbered_tests, press, text_in};

/// As many tests as a large solution has.
const TEST_COUNT: usize = 32_000;

/// The groups above the tests of [`numbered_tests`]: the project, the namespace and the class.
const GROUP_COUNT: usize = 3;

/// Returns the names of the rows in `part`, a part of the state of the rows.
fn names_in(part: &Value) -> Vec<String> {
    part.get("rows").and_then(Value::as_array).into_iter().flatten().map(|row| text_in(row, "name")).collect()
}

/// Covers TESTEXP-112 and reading-long-state.md: the state of the rows gives the part that is asked for, never more than its limit, and says how many rows
/// and tests there are.
#[test]
fn tests_state_when_there_are_very_many_tests_should_return_only_the_part_that_is_asked_for() {
    // Arrange
    let shell = TestExplorerShell::with_tests(numbered_tests(TEST_COUNT)).expect("the shell can be set up");
    shell.run(EXPAND_ALL, &[]);
    let row_count = TEST_COUNT + GROUP_COUNT;

    // Act
    let first = shell.part_state(0, 5);
    let last = shell.part_state(row_count - 2, 50);
    let too_many = shell.part_state(10, usize::MAX);
    let behind_the_end = shell.part_state(row_count + 10, 5);

    // Assert
    assert_eq!(names_in(&first), ["Shop.Tests (32000)", "Shop.Tests.Orders (32000)", "ManyTests (32000)", "Test00000", "Test00001"]);
    assert_eq!((first.get("rowCount"), first.get("firstRow"), first.get("testCount")), (Some(&json!(row_count)), Some(&json!(0)), Some(&json!(TEST_COUNT))));
    assert_eq!(names_in(&last), ["Test31998", "Test31999"]);
    assert_eq!(names_in(&too_many).len(), StatePart::MAXIMUM_COUNT);
    assert_eq!(names_in(&behind_the_end), Vec::<String>::new());
}

/// Covers AGENTS.md rules 24 and 46: the window draws and tells only the rows on the screen, however many there are, and the keys go through all of them.
#[test]
fn window_state_when_there_are_very_many_tests_should_hold_only_the_rows_on_the_screen() {
    // Arrange
    let mut shell = TestExplorerShell::with_tests(numbered_tests(TEST_COUNT)).expect("the shell can be set up");
    shell.run(EXPAND_ALL, &[]);
    let mut window = shell.open_window();
    shell.run(SELECT, &[("row", &shell.key_of("Shop.Tests (32000)"))]);

    // Act
    let at_the_top = shell.cells("test");
    press(&mut window, "end");
    let at_the_end = shell.cells("test");
    let selected_count = shell.window_state("selectedCount");

    // Assert
    assert!((1..200).contains(&at_the_top.len()), "{} rows", at_the_top.len());
    assert_eq!(at_the_top.first().map(String::as_str), Some("Shop.Tests (32000)"));
    assert!((1..200).contains(&at_the_end.len()), "{} rows", at_the_end.len());
    assert_eq!(at_the_end.last().map(String::as_str), Some("Test31999"));
    assert_eq!(selected_count, json!(1));
}

/// Covers TESTEXP-026 and TESTEXP-040: folding, selecting a range over all rows and clearing work on very many tests, and the counters count them all.
#[test]
fn commands_when_there_are_very_many_tests_should_fold_select_and_clear_them_all() {
    // Arrange
    let shell = TestExplorerShell::with_tests(numbered_tests(TEST_COUNT)).expect("the shell can be set up");
    shell.run(EXPAND_ALL, &[]);
    let row_count = TEST_COUNT + GROUP_COUNT;
    let last_key = text_in(shell.part_state(row_count - 1, 1).pointer("/rows/0").unwrap_or(&Value::Null), "key");

    // Act
    shell.run(SELECT, &[("row", &shell.key_of("Shop.Tests (32000)"))]);
    let range = shell.run(SELECT, &[("row", &last_key), ("selection", "range")]);
    let selected_count = shell.window_state("selectedCount");
    let cleared = shell.run("test.clear-results", &[]);
    let folded = (shell.run(COLLAPSE_ALL, &[]), shell.names());

    // Assert
    assert_eq!((range, selected_count), (CommandOutcome::Completed, json!(row_count)));
    assert_eq!(cleared, CommandOutcome::Completed);
    assert_eq!(folded, (CommandOutcome::Completed, vec!["Shop.Tests (32000)".to_owned()]));
    assert_eq!(text_in(&shell.counter("notRun"), "text"), "32000");
}
