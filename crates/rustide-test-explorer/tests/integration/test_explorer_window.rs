//! Integration tests for the Test Explorer's window: its registration, its toolbar, its status line and its columns (TESTEXP-001 to TESTEXP-004, TESTEXP-013,
//! TESTEXP-014 and TESTEXP-021).

use rustide_commands::CommandOutcome;
use rustide_test_explorer::{TEST_EXPLORER_WINDOW, register_test_explorer};
use serde_json::{Value, json};

use crate::test_explorer_shell::{SHOW, TestExplorerShell, sample_tests, text_in};

/// The toolbar, left to right: the command of each control, or the kind of what is none (TESTEXP-002).
const TOOLBAR: [&str; 15] = [
    "test.run-all-in-view",
    "test.run",
    "test.repeat-last-run",
    "test.run-failed",
    "separator",
    "test.clear-all-filters",
    "separator",
    "counters",
    "separator",
    "test.open-playlist-menu",
    "test.group-by",
    "test.expand-all",
    "test.collapse-all",
    "test.open-options-menu",
    "test.search",
];

/// The controls whose commands run tests.
const RUN_BUTTONS: [&str; 3] = ["test.run-all-in-view", "test.run", "test.run-failed"];

/// Returns whether the Test Explorer can be seen.
fn is_shown(shell: &TestExplorerShell) -> bool {
    shell.context.read(|app| shell.docking.read(app).is_shown(TEST_EXPLORER_WINDOW))
}

/// Returns what stands in the toolbar, left to right: the command of a control, or else its kind.
fn toolbar(shell: &TestExplorerShell) -> Vec<String> {
    let controls = shell.window_state("toolbar").as_array().cloned().unwrap_or_default();
    controls.iter().map(|control| if control.get("command").is_some() { text_in(control, "command") } else { text_in(control, "kind") }).collect()
}

/// Returns the field `field` of the toolbar's control for each of `commands`.
fn of_controls<const COUNT: usize>(shell: &TestExplorerShell, commands: [&'static str; COUNT], field: &str) -> [(&'static str, Value); COUNT] {
    commands.map(|command| (command, shell.control(command).get(field).cloned().unwrap_or_default()))
}

/// Covers AGENTS.md rule 57: a feature registers once.
#[test]
fn register_test_explorer_when_called_twice_should_return_an_error() {
    // Arrange
    let shell = TestExplorerShell::new().expect("the shell can be set up");

    // Act
    let second = shell.context.update(|app| register_test_explorer(app, &shell.solution, &shell.docking, shell.options()));

    // Assert
    assert!(second.is_err(), "{second:?}");
}

/// Covers TESTEXP-001, TESTEXP-002, TESTEXP-004 and TESTEXP-021: View > Test Explorer shows the window, which is closed before, with its toolbar, its status
/// line and its columns.
#[test]
fn show_when_run_should_show_the_window_with_its_toolbar_its_status_line_and_its_columns() {
    // Arrange
    let shell = TestExplorerShell::new().expect("the shell can be set up");
    let was_shown = is_shown(&shell);

    // Act
    let outcome = shell.run(SHOW, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((was_shown, is_shown(&shell)), (false, true));
    assert_eq!(toolbar(&shell), TOOLBAR);
    assert_eq!(shell.window_state("statusLine"), json!("Ready"));
    let headings: Vec<String> = shell.window_state("columns").as_array().into_iter().flatten().map(|column| text_in(column, "heading")).collect();
    assert_eq!(headings, ["Test", "Duration", "Traits", "Error Message"]);
}

/// Covers TESTEXP-002: the tooltip of a button is its name, with its shortcut in parentheses when it has one.
#[test]
fn window_state_when_read_should_give_each_button_its_name_and_its_shortcut_as_the_tooltip() {
    // Arrange
    let shell = TestExplorerShell::new().expect("the shell can be set up");
    let expected = [
        ("test.run-all-in-view", "Run All Tests In View (Ctrl+R, V)"),
        ("test.run", "Run (Ctrl+R, T)"),
        ("test.repeat-last-run", "Repeat Last Run (Ctrl+R, L)"),
        ("test.run-failed", "Run Failed Tests (Ctrl+R, F)"),
        ("test.clear-all-filters", "Clear All Filters (Ctrl+D, Ctrl+F)"),
        ("test.open-playlist-menu", "Open Playlist File"),
        ("test.group-by", "Group By"),
        ("test.expand-all", "Expand All"),
        ("test.collapse-all", "Collapse All"),
        ("test.open-options-menu", "Options"),
    ];

    // Act
    let tooltips = of_controls(&shell, expected.map(|(command, _)| command), "tooltip");

    // Assert
    assert_eq!(tooltips, expected.map(|(command, tooltip)| (command, json!(tooltip))));
}

/// Covers AGENTS.md rule 30, NOTDONE-005 and NOTDONE-006: what does nothing yet says so, also a button whose menu has no row that works. The buttons that
/// run tests and the two that fold the groups work, and so does the gear, whose menu has a row that works: Options... (TESTEXP-070).
#[test]
fn window_state_when_a_command_is_not_built_should_mark_its_button() {
    // Arrange
    let shell = TestExplorerShell::new().expect("the shell can be set up");
    let expected = [
        ("test.run-all-in-view", true),
        ("test.run", true),
        ("test.repeat-last-run", true),
        ("test.run-failed", true),
        ("test.clear-all-filters", false),
        ("test.open-playlist-menu", false),
        ("test.group-by", false),
        ("test.expand-all", true),
        ("test.collapse-all", true),
        ("test.open-options-menu", true),
        ("test.search", false),
    ];

    // Act
    let marks = of_controls(&shell, expected.map(|(command, _)| command), "isImplemented");

    // Assert
    assert_eq!(marks, expected.map(|(command, is_implemented)| (command, json!(is_implemented))));
}

/// Covers TESTEXP-014 and TESTEXP-002: without a solution the list is empty and says nothing, and the run buttons are disabled. With one they can be pressed,
/// but for Repeat Last Run, which has nothing to repeat before the first run.
#[test]
fn window_state_when_no_solution_is_open_should_show_no_rows_and_disable_the_run_buttons() {
    // Arrange
    let mut shell = TestExplorerShell::new().expect("the shell can be set up");
    shell.run(SHOW, &[]);

    // Act
    let without_solution = (shell.rows(), shell.window_state("message"), of_controls(&shell, RUN_BUTTONS, "isEnabled"));
    shell.open_solution();
    let with_solution = (of_controls(&shell, RUN_BUTTONS, "isEnabled"), shell.control("test.repeat-last-run").get("isEnabled").cloned());

    // Assert
    assert_eq!(without_solution, (Vec::new(), Value::Null, RUN_BUTTONS.map(|command| (command, json!(false)))));
    assert_eq!(with_solution, (RUN_BUTTONS.map(|command| (command, json!(true))), Some(json!(false))));
}

/// Covers TESTEXP-013: a solution without tests has a sentence in place of the rows, which goes when tests are found.
#[test]
fn window_state_when_the_solution_has_no_tests_should_say_so_in_place_of_the_rows() {
    // Arrange
    let mut shell = TestExplorerShell::new().expect("the shell can be set up");
    shell.open_solution();

    // Act
    let without_tests = shell.window_state("message");
    shell.find(sample_tests());
    let with_tests = shell.window_state("message");

    // Assert
    assert!(without_tests.as_str().is_some_and(|message| message.ends_with('.') && message.contains("test")), "{without_tests}");
    assert_eq!(with_tests, Value::Null);
}
