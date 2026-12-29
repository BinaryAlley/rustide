//! Integration tests for the widths and the order of the columns (ERRORLIST-017, with LISTCOL-001 to LISTCOL-012). What every list has in common is tested
//! with the list itself.

use gpui::px;
use rustide_commands::CommandOutcome;
use rustide_user_interface::{
    Setting, SettingsRegistry,
    fixtures::{drag_column_line, drag_heading_before},
};
use rustide_workspace::Severity;
use serde_json::{Value, json};

use crate::error_list_shell::{ErrorListShell, ORDERS, bounds_of, cell_selector, heading_selector, located, text_in};

/// Moves the column of the argument `column` before that of the argument `before`.
const MOVE_COLUMN: &str = "error-list.move-column";

/// Makes the column of the argument `column` as wide as the argument `width` says.
const SET_COLUMN_WIDTH: &str = "error-list.set-column-width";

/// Returns the shell with one entry.
fn with_an_entry() -> Result<ErrorListShell, String> {
    ErrorListShell::with_entries([located(Severity::Error, "Shop", ORDERS, 7, "broken")])
}

/// Returns the ids of the columns as the state of the window lists them.
fn columns(shell: &ErrorListShell) -> Vec<String> {
    shell.window_state("columns").as_array().into_iter().flatten().map(|column| text_in(column, "column")).collect()
}

/// Returns the arrangement that is kept in the settings.
fn kept(shell: &ErrorListShell) -> Value {
    let setting = Setting { name: "error-list.columns", default: Value::Null, description: "" };
    shell.context.read(|app| SettingsRegistry::get(app, &setting))
}

/// Covers ERRORLIST-017, LISTCOL-002, LISTCOL-010 and LISTCOL-012: a heading that is dragged takes its column with it, also when it has only a glyph, and the
/// settings keep the order, that of the hidden columns with it.
#[test]
fn heading_when_dragged_should_move_its_column_and_keep_the_order() {
    // Arrange
    let mut shell = with_an_entry().expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    drag_heading_before(&mut window, "error-list", "line", "code");
    drag_heading_before(&mut window, "error-list", "severity", "project");

    // Assert
    let expected = ["line", "code", "description", "severity", "project", "file"];
    assert_eq!(columns(&shell), expected);
    let order = ["line", "code", "description", "severity", "project", "path", "file", "column", "source", "tool"];
    assert_eq!(kept(&shell).get("order"), Some(&json!(order)));
    let lefts = expected.map(|column| [heading_selector(column), cell_selector(0, column)].map(|drawn| bounds_of(&mut window, drawn).left()));
    assert!(lefts.windows(2).all(|pair| pair[0][0] < pair[1][0] && pair[0][1] < pair[1][1]), "{lefts:?}");
}

/// Covers ERRORLIST-017 and LISTCOL-001: a line that is dragged changes the column at its left, down to its narrowest width, and the settings keep it.
#[test]
fn line_when_dragged_should_change_the_width_and_keep_it() {
    // Arrange
    let mut shell = with_an_entry().expect("the shell can be set up");
    let mut window = shell.open_window();
    let [code, severity] = ["code", "severity"].map(|column| bounds_of(&mut window, heading_selector(column)).size.width);

    // Act
    let wider = drag_column_line(&mut window, "error-list", "code", 30.0);
    let narrowest = drag_column_line(&mut window, "error-list", "severity", -500.0);

    // Assert
    assert!((wider - code - px(30.0)).abs() < px(1.0), "{code:?} became {wider:?}");
    assert_eq!(narrowest, severity, "the column of the glyph is as narrow at first as it can be");
    assert_eq!(shell.window_state("columnWidths").get("code"), Some(&json!(usize::from(wider.round()))));
    assert!(kept(&shell).pointer("/widths/code").is_some(), "{}", kept(&shell));
}

/// Covers ERRORLIST-061 and LISTCOL-011: the commands do the same as the mouse, before the window is on the screen and while it is.
#[test]
fn column_commands_when_run_should_arrange_the_columns() {
    // Arrange
    let mut shell = with_an_entry().expect("the shell can be set up");

    // Act
    let moved = shell.run(MOVE_COLUMN, &[("column", "file"), ("before", "severity")]);
    let without_a_window = columns(&shell);
    let mut window = shell.open_window();
    let sized = shell.run(SET_COLUMN_WIDTH, &[("column", "file"), ("width", "222")]);
    let last = shell.run(MOVE_COLUMN, &[("column", "code")]);
    window.run_until_parked();
    let refused = [shell.run(MOVE_COLUMN, &[("column", "size")]), shell.run(SET_COLUMN_WIDTH, &[("column", "file")])];

    // Assert
    assert_eq!([moved, sized, last], [(); 3].map(|()| CommandOutcome::Completed));
    assert_eq!(without_a_window, ["file", "severity", "code", "description", "project", "line"]);
    assert_eq!(columns(&shell), ["file", "severity", "description", "project", "line", "code"]);
    assert_eq!(bounds_of(&mut window, heading_selector("file")).size.width, px(222.0));
    let widths = shell.window_state("columnWidths");
    assert_eq!((widths.get("file"), widths.get("description")), (Some(&json!(222)), Some(&Value::Null)));
    assert!(refused.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { message } if !message.is_empty())), "{refused:?}");
}
