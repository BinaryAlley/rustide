//! Integration tests for the order of the columns of the results, and for the commands that arrange them (FINDFILES-074, with LISTCOL-002 to LISTCOL-012).
//! What every list has in common is tested with the list itself.

use gpui::px;
use rustide_commands::CommandOutcome;
use rustide_user_interface::fixtures::drag_heading_before;
use serde_json::{Value, json};

use crate::{
    results_menu::{columns, heading},
    results_window::{searched, three_lines},
    window_shell::{WindowShell, bounds_of},
};

/// Moves the column of the argument `column` before that of the argument `before`.
const MOVE_COLUMN: &str = "find-in-files.move-column";

/// Makes the column of the argument `column` as wide as the argument `width` says.
const SET_COLUMN_WIDTH: &str = "find-in-files.set-column-width";

/// Covers FINDFILES-074, LISTCOL-002, LISTCOL-004 and LISTCOL-010: a heading that is dragged takes its column with it and sorts nothing, and the order is
/// there after a restart.
#[test]
fn heading_when_dragged_should_move_its_column_for_good() {
    // Arrange
    let files = three_lines();
    let folder = tempfile::tempdir().expect("a temporary folder can be made");
    let mut windows = WindowShell::with_settings(Some(&files), Some(folder.path())).expect("the shell can be set up");
    windows.shell.find("Total", &[]);
    let unsorted = windows.results_window("sorting");

    // Act
    drag_heading_before(&mut windows.main, "find-results", "line", "code");
    windows.shell.settle();
    let moved = (columns(&windows), windows.results_window("sorting"));
    drop(windows);
    let mut restarted = WindowShell::with_settings(Some(&files), Some(folder.path())).expect("the shell can be set up");
    restarted.shell.find("Total", &[]);

    // Assert
    let expected = ["line", "code", "file", "column"].map(str::to_owned).to_vec();
    assert_eq!(moved, (expected.clone(), unsorted));
    assert_eq!(columns(&restarted), expected);
    let [line, code] = ["line", "code"].map(|column| bounds_of(&mut restarted.main, heading(column)));
    assert!(line.right() <= code.left() + px(1.0), "{line:?} before {code:?}");
}

/// Covers FINDFILES-074 and LISTCOL-011: the commands do the same as the mouse. List View has no columns, so that they cannot be used there.
#[test]
fn column_commands_when_run_should_arrange_the_columns_outside_of_list_view() {
    // Arrange
    let (windows, _files) = searched().expect("the shell can be set up");

    // Act
    let moved = windows.shell.run(MOVE_COLUMN, &[("column", "file"), ("before", "code")]);
    let sized = windows.shell.run(SET_COLUMN_WIDTH, &[("column", "file"), ("width", "180")]);
    let (order, widths) = (columns(&windows), windows.results_window("columnWidths"));
    windows.shell.run("find-in-files.list-view", &[]);
    let in_list_view = [MOVE_COLUMN, SET_COLUMN_WIDTH].map(|command| windows.shell.is_enabled(command));
    windows.shell.run("find-in-files.list-view", &[]);
    let in_the_table = [MOVE_COLUMN, SET_COLUMN_WIDTH].map(|command| windows.shell.is_enabled(command));

    // Assert
    assert_eq!([moved, sized], [(); 2].map(|()| CommandOutcome::Completed));
    assert_eq!(order, ["file", "code", "line", "column"]);
    assert_eq!((widths.get("file"), widths.get("code")), (Some(&json!(180)), Some(&Value::Null)));
    assert_eq!((in_list_view, in_the_table), ([false; 2], [true; 2]));
}
