//! Integration tests for the groups of types and the menu of the filter (MEMPROF-061, MEMPROF-062).

use gpui::MouseButton;
use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::{
    profiler_shell::{ProfilerShell, grown_heap, profiling},
    profiler_window::{click, draw, open_window},
};

/// Returns the shell with the types of a snapshot in view.
fn with_types() -> ProfilerShell {
    let shell = profiling(&grown_heap());
    shell.run("memory-profiler.take-snapshot", &[]);
    shell.settle();
    shell.open_snapshot(0);
    shell
}

/// Returns the rows in view.
fn rows(shell: &ProfilerShell) -> Vec<Value> {
    shell.rows(0, 100).get("rows").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns the name of the row that is called `name`.
fn row_named(shell: &ProfilerShell, name: &str) -> String {
    let found = rows(shell).into_iter().find(|row| row.get("name") == Some(&json!(name)));
    found.and_then(|row| row.get("row").and_then(Value::as_str).map(str::to_owned)).unwrap_or_default()
}

/// Covers MEMPROF-061: the outermost namespaces have the sums of all below them, and one that is opened lists its types.
#[test]
fn run_when_the_types_are_grouped_should_list_namespaces_with_their_sums() {
    // Arrange
    let shell = with_types();

    // Act
    let outcome = shell.run("memory-profiler.group-types", &[("grouping", "namespace")]);
    shell.settle();
    let closed = rows(&shell);
    let shop = row_named(&shell, "Shop");
    shell.run("memory-profiler.toggle-row", &[("row", &shop)]);
    shell.settle();
    let opened = rows(&shell);

    // Assert
    let bytes = |row: &Value| row.get("bytes").and_then(Value::as_u64).unwrap_or_default();
    let (total, groups) = closed.split_first().expect("there is a row with the sum");
    assert_eq!((outcome, shell.state("/table/grouping")), (CommandOutcome::Completed, json!("namespace")));
    assert_eq!(bytes(total), groups.iter().map(bytes).sum::<u64>());
    assert!(groups.iter().all(|row| row.get("isOpen") == Some(&json!(false)) && row.get("level") == Some(&json!(0))), "{groups:?}");
    let place = opened.iter().position(|row| row.get("row") == Some(&json!(shop))).expect("the group is still there");
    let array = opened.iter().skip(place).find(|row| row.get("row") == Some(&json!("type-2")));
    assert_eq!(array.and_then(|row| row.get("level")), Some(&json!(1)));
}

/// Covers MEMPROF-061 and MEMPROF-062: with a filter the groups that have a match are open, and the others are not there.
#[test]
fn run_when_grouped_types_are_filtered_should_open_the_groups_with_a_match() {
    // Arrange
    let shell = with_types();
    shell.run("memory-profiler.group-types", &[("grouping", "namespace")]);

    // Act
    shell.run("memory-profiler.filter", &[("text", "ord*]")]);
    shell.settle();

    // Assert
    let names: Vec<_> = shell.column("name").into_iter().skip(1).collect();
    assert_eq!(names, ["Shop", "Order[]"]);
}

/// Covers MEMPROF-062: the menu lists only the generic types or leaves them out, and takes that back.
#[test]
fn run_when_a_kind_is_chosen_should_list_or_leave_out_its_types() {
    // Arrange
    let shell = with_types();
    let mut chosen = Vec::new();

    // Act
    for mode in ["only", "without", "without"] {
        shell.run("memory-profiler.filter-kind", &[("kind", "generic"), ("mode", mode)]);
        shell.settle();
        let listed = shell.column("row");
        chosen.push((listed.contains(&json!("type-0")), listed.contains(&json!("type-2"))));
    }
    let wrong = shell.run("memory-profiler.filter-kind", &[("kind", "large"), ("mode", "only")]);

    // Assert
    assert_eq!(chosen, [(true, false), (false, true), (true, true)]);
    assert!(matches!(wrong, CommandOutcome::Failed { .. }), "{wrong:?}");
}

/// Covers MEMPROF-061 and MEMPROF-062: the buttons above the table open the menus, whose rows run the commands.
#[test]
fn simulate_click_when_a_menu_is_opened_should_show_its_rows() {
    // Arrange
    let shell = with_types();
    let mut window = open_window(&shell);

    // Act
    click(&mut window, "memory-profiler.open-grouping-menu-button", MouseButton::Left, 1);
    draw(&mut window);
    let menu = shell.state("/menu");
    click(&mut window, "menu-0-row-1", MouseButton::Left, 1);
    shell.settle();

    // Assert
    assert_eq!((menu, shell.state("/menu")), (json!("grouping"), Value::Null));
    assert_eq!(shell.state("/table/grouping"), "namespace");
}
