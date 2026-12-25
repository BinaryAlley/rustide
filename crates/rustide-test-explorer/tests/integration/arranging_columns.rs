//! Integration tests for the widths and the order of the columns (TESTEXP-049, with LISTCOL-001 to LISTCOL-012). What every list has in common is tested with
//! the list itself.

use gpui::px;
use rustide_commands::CommandOutcome;
use rustide_user_interface::{
    Setting, SettingsRegistry,
    fixtures::{drag_column_line, drag_heading_before},
};
use serde_json::{Value, json};

use crate::test_explorer_shell::{TestExplorerShell, bounds_of, selector, text_in};

/// Moves the column of the argument `column` before that of the argument `before`.
const MOVE_COLUMN: &str = "test.move-column";

/// Makes the column of the argument `column` as wide as the argument `width` says.
const SET_COLUMN_WIDTH: &str = "test.set-column-width";

/// Returns the ids of the columns as the state of the window lists them.
fn columns(shell: &TestExplorerShell) -> Vec<String> {
    shell.window_state("columns").as_array().into_iter().flatten().map(|column| text_in(column, "column")).collect()
}

/// Returns the arrangement that is kept in the settings.
fn kept(shell: &TestExplorerShell) -> Value {
    let setting = Setting { name: "test-explorer.columns", default: Value::Null, description: "" };
    shell.context.read(|app| SettingsRegistry::get(app, &setting))
}

/// Returns the debug selector of the heading of the column `column`.
fn heading(column: &str) -> &'static str {
    selector(format!("test-explorer-heading-{column}"))
}

/// Covers TESTEXP-049, LISTCOL-002 and LISTCOL-010: a heading that is dragged takes its column with it, and the tree goes with the column Test and still folds.
/// The settings keep the order.
#[test]
fn heading_when_dragged_should_move_its_column_and_the_tree_with_it() {
    // Arrange
    let mut shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    let mut window = shell.open_window();
    let first = shell.names().first().cloned().unwrap_or_default();

    // Act
    drag_heading_before(&mut window, "test-explorer", "duration", "test");
    let folded = shell.run_on("test.collapse", &first);
    window.run_until_parked();

    // Assert
    let expected = ["duration", "test", "traits", "message"];
    assert_eq!((columns(&shell), kept(&shell).get("order").cloned()), (expected.map(str::to_owned).to_vec(), Some(json!(expected))));
    let [name, name_heading, duration_heading] =
        [selector(format!("{}-test", shell.row_of(&first))), heading("test"), heading("duration")].map(|drawn| bounds_of(&mut window, drawn));
    assert!(name.left() >= name_heading.left() && name_heading.left() >= duration_heading.right() - px(1.0), "{name:?} under {name_heading:?}");
    assert_eq!((folded, shell.cells("test").first()), (CommandOutcome::Completed, Some(&first)));
}

/// Covers TESTEXP-049 and LISTCOL-001: a line that is dragged changes the column at its left, and the settings keep it.
#[test]
fn line_when_dragged_should_change_the_width_and_keep_it() {
    // Arrange
    let mut shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");
    let mut window = shell.open_window();
    let before = bounds_of(&mut window, heading("duration")).size.width;

    // Act
    let wider = drag_column_line(&mut window, "test-explorer", "duration", 30.0);

    // Assert
    assert!((wider - before - px(30.0)).abs() < px(1.0), "{before:?} became {wider:?}");
    assert_eq!(shell.window_state("columnWidths").get("duration"), Some(&json!(usize::from(wider.round()))));
    assert!(kept(&shell).pointer("/widths/duration").is_some(), "{}", kept(&shell));
}

/// Covers TESTEXP-049, TESTEXP-113 and LISTCOL-011: the commands do the same as the mouse, before the window is on the screen and while it is.
#[test]
fn column_commands_when_run_should_arrange_the_columns() {
    // Arrange
    let mut shell = TestExplorerShell::with_sample_tests().expect("the shell can be set up");

    // Act
    let moved = shell.run(MOVE_COLUMN, &[("column", "message"), ("before", "test")]);
    let without_a_window = columns(&shell);
    let mut window = shell.open_window();
    let sized = shell.run(SET_COLUMN_WIDTH, &[("column", "traits"), ("width", "77")]);
    window.run_until_parked();
    let refused = [shell.run(MOVE_COLUMN, &[("column", "state")]), shell.run(SET_COLUMN_WIDTH, &[("column", "traits")])];

    // Assert
    assert_eq!([moved, sized], [(); 2].map(|()| CommandOutcome::Completed));
    assert_eq!(without_a_window, ["message", "test", "duration", "traits"]);
    assert_eq!(bounds_of(&mut window, heading("traits")).size.width, px(77.0));
    let widths = shell.window_state("columnWidths");
    assert_eq!((widths.get("traits"), widths.get("test")), (Some(&json!(77)), Some(&Value::Null)));
    assert!(refused.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { message } if !message.is_empty())), "{refused:?}");
}
