//! Integration tests for the order of the columns, and for the commands that arrange them (TASKLIST-032, TASKLIST-043, with LISTCOL-002 to LISTCOL-012). What
//! every list has in common is tested with the list itself.

use gpui::px;
use rustide_commands::CommandOutcome;
use rustide_user_interface::fixtures::drag_heading_before;
use serde_json::{Value, json};

use crate::{
    harbor::copied,
    task_list_shell::{SHOP_TASKS, TaskListShell, bounds_of, heading_selector, shop},
};

/// Moves the column of the argument `column` before that of the argument `before`.
const MOVE_COLUMN: &str = "task-list.move-column";

/// Makes the column of the argument `column` as wide as the argument `width` says.
const SET_COLUMN_WIDTH: &str = "task-list.set-column-width";

/// Covers TASKLIST-032, TASKLIST-070, LISTCOL-002 and LISTCOL-004: a heading that is dragged takes its column with it and sorts nothing, and the settings keep
/// the order.
#[test]
fn heading_when_dragged_should_move_its_column_and_sort_nothing() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    drag_heading_before(&mut window, "task-list", "file", "description");
    shell.settle();

    // Assert
    assert_eq!(shell.columns(), ["priority", "file", "description", "project", "line"]);
    assert_eq!(shell.window_state("sorting"), Value::Null);
    assert!(shell.setting("task-list.columns").get("order").is_some_and(Value::is_array), "{}", shell.setting("task-list.columns"));
    let [file, description] = ["file", "description"].map(|column| bounds_of(&mut window, heading_selector(column)));
    assert!(file.right() <= description.left() + px(1.0), "{file:?} before {description:?}");
}

/// Covers TASKLIST-061, LISTCOL-008 and LISTCOL-011: the commands do the same as the mouse, also without a window, and only the widths can be locked.
#[test]
fn column_commands_when_run_should_arrange_the_columns() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    // Act
    let sized = shell.run(SET_COLUMN_WIDTH, &[("column", "file"), ("width", "123")]);
    shell.run("task-list.lock-column-widths", &[]);
    let while_locked = shell.run(SET_COLUMN_WIDTH, &[("column", "file"), ("width", "321")]);
    let moved = [shell.run(MOVE_COLUMN, &[("column", "line"), ("before", "priority")]), shell.run(MOVE_COLUMN, &[("column", "project")])];
    let refused = shell.run(MOVE_COLUMN, &[("column", "severity")]);

    // Assert
    assert_eq!((sized, moved), (CommandOutcome::Completed, [CommandOutcome::Completed, CommandOutcome::Completed]));
    assert!([&while_locked, &refused].iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { message } if !message.is_empty())), "{while_locked:?}");
    assert_eq!(shell.columns(), ["line", "priority", "description", "file", "project"]);
    let widths = shell.window_state("columnWidths");
    assert_eq!((widths.get("file"), widths.get("description")), (Some(&json!(123)), Some(&Value::Null)));
}

/// Covers TASKLIST-043: Copy writes the cells from left to right as the columns stand, also one that was hidden at first.
#[test]
fn copy_when_a_column_was_moved_should_write_the_cells_in_the_order_shown() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let task = SHOP_TASKS.first().copied().unwrap_or_default();
    shell.select(task, "only");
    shell.run("task-list.copy", &[]);
    let before: Vec<String> = copied(&shell).split('\t').map(str::to_owned).collect();

    // Act
    shell.run(MOVE_COLUMN, &[("column", "description"), ("before", "priority")]);
    shell.run("task-list.copy", &[]);

    // Assert
    let after: Vec<String> = copied(&shell).split('\t').map(str::to_owned).collect();
    let [priority, description, rest @ ..] = before.as_slice() else { panic!("a line has five cells: {before:?}") };
    assert_eq!(after, [&[description.clone(), priority.clone()][..], rest].concat());
    assert_eq!(description, task);
}
