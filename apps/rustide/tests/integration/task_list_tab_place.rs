//! Integration tests for where the tab of the Task List stands among the tool windows below the documents (specs/task-list/task-list.md, TASKLIST-001).

use rustide_commands::CommandOutcome;
use serde_json::Value;

use crate::edit_shell::EditShell;

/// Returns the tool windows of the tab group in `node`, a part of the docked layout, that holds the tool window `id`, in the order of their tabs; none when
/// no group holds it.
fn group_of(node: &Value, id: &str) -> Vec<String> {
    let windows: Vec<String> = node.get("windows").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_owned).collect();
    if windows.iter().any(|window| window == id) {
        return windows;
    }
    let children = node.get("children").and_then(Value::as_array).cloned().unwrap_or_default();
    children.iter().filter_map(|child| child.get("node")).map(|child| group_of(child, id)).find(|group| !group.is_empty()).unwrap_or_default()
}

/// Covers TASKLIST-001: the Task List opens as a tab at the bottom, in the group of the Error List, after the Error List and before Find Symbol Results.
#[test]
fn show_when_the_task_list_and_find_symbol_results_are_open_should_put_the_tab_of_the_task_list_between_the_error_list_and_them() {
    // Arrange
    let shell = EditShell::new().expect("the workbench can be created");

    // Act
    let shown = shell.run("view.task-list", &[]);
    let results = shell.run("window.show-tool-window", &[("toolWindow", "find-symbol-results")]);
    let docked = shell.state("shell.docking").pointer("/layout/docked").cloned().unwrap_or_default();

    // Assert
    let group = group_of(&docked, "task-list");
    let place = |id: &str| group.iter().position(|window| window == id);
    let places = (place("error-list"), place("task-list"), place("find-symbol-results"));
    assert_eq!((shown, results), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert!(
        matches!(places, (Some(error_list), Some(task_list), Some(symbol_results)) if error_list < task_list && task_list < symbol_results),
        "the tabs of the group of the Task List: {group:?}"
    );
}
