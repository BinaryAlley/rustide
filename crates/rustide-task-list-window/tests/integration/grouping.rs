//! Integration tests for the groups (TASKLIST-038, TASKLIST-042, TASKLIST-070).

use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::task_list_shell::{SELECT, SHOP_TASKS, TaskListShell, shop, shop_tasks, text_in};

/// Switches the groups by the column of the argument `column` on or off (TASKLIST-038).
const GROUP_BY: &str = "task-list.group-by";

/// Collapses or expands the group of the argument `group` (TASKLIST-038).
const TOGGLE_GROUP: &str = "task-list.toggle-group";

/// The setting with the columns of the groups (TASKLIST-070).
const GROUPING_SETTING: &str = "task-list.grouping";

/// Returns the groups on the screen: what each says, what the state calls it, and whether it is expanded.
fn groups(shell: &TaskListShell) -> Vec<(String, String, bool)> {
    let rows = shell.rows();
    let of_groups = rows.iter().filter(|row| text_in(row, "kind") == "group");
    of_groups.map(|row| (text_in(row, "text"), text_in(row, "group"), row.get("isExpanded") == Some(&json!(true)))).collect()
}

/// Covers TASKLIST-038 and TASKLIST-070: grouping by project puts a row with the name and the number of tasks before the tasks of each project, the tasks
/// without a project last, and the settings remember it.
#[test]
fn group_by_when_the_project_is_chosen_should_put_the_tasks_under_their_projects() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let _window = shell.open_window();

    // Act
    let outcome = shell.run(GROUP_BY, &[("column", "project")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let expected: Vec<&str> = ["Shop.App (4)"]
        .into_iter()
        .chain(shop_tasks(1..5))
        .chain(["Shop.Core (2)"])
        .chain(shop_tasks(0..1))
        .chain(shop_tasks(5..6))
        .chain(["No project (1)"])
        .chain(shop_tasks(6..7))
        .collect();
    assert_eq!(shell.row_texts(), expected);
    assert_eq!(
        groups(&shell),
        [("Shop.App (4)", "Shop.App", true), ("Shop.Core (2)", "Shop.Core", true), ("No project (1)", "", true)].map(|(text, group, is_expanded)| (
            text.to_owned(),
            group.to_owned(),
            is_expanded
        ))
    );
    assert_eq!((shell.window_state("grouping"), shell.setting(GROUPING_SETTING)), (json!("project"), json!("project")));
}

/// Covers TASKLIST-038 and TASKLIST-070: choosing a column of the groups again takes that level away, and without a level the grouping has ended.
#[test]
fn group_by_when_run_again_should_take_that_level_away_until_none_is_left() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let _window = shell.open_window();
    shell.run(GROUP_BY, &[("column", "project")]);
    shell.run(GROUP_BY, &[("column", "priority")]);

    // Act
    shell.run(GROUP_BY, &[("column", "project")]);
    let by_priority = (groups(&shell), shell.window_state("grouping"));
    shell.run(GROUP_BY, &[("column", "priority")]);

    // Assert
    let expected =
        [("High (1)", "High", true), ("Normal (6)", "Normal", true)].map(|(text, group, is_expanded)| (text.to_owned(), group.to_owned(), is_expanded));
    assert_eq!(by_priority, (expected.to_vec(), json!("priority")));
    assert_eq!(
        (shell.row_texts(), shell.window_state("grouping"), shell.setting(GROUPING_SETTING)),
        (SHOP_TASKS.map(str::to_owned).to_vec(), Value::Null, Value::Null)
    );
}

/// Covers TASKLIST-038: a group of File is one file, so two files with the same name are two groups, and the groups of Path are folders.
#[test]
fn group_by_when_two_files_have_the_same_name_should_make_two_groups_of_them() {
    // Arrange
    let mut files = SolutionOnDisk::new();
    files.write("Shop/Depot/Front/Item.cs", "// TODO: front\n");
    files.write("Shop/Depot/Back/Item.cs", "// TODO: back\n// HACK: back again\n");
    files.add_project("Depot", &["Shop/Depot/Front/Item.cs", "Shop/Depot/Back/Item.cs"]);
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let _window = shell.open_window();
    let (back, front) = (files.path("Shop/Depot/Back"), files.path("Shop/Depot/Front"));

    // Act
    shell.run(GROUP_BY, &[("column", "file")]);
    let by_file = (shell.row_texts(), groups(&shell));
    shell.run(GROUP_BY, &[("column", "file")]);
    shell.run(GROUP_BY, &[("column", "path")]);

    // Assert
    assert_eq!(by_file.0, ["Item.cs (2)", "TODO: back", "HACK: back again", "Item.cs (1)", "TODO: front"]);
    let named: Vec<String> = by_file.1.into_iter().map(|(_, group, _)| group).collect();
    assert_eq!(named, [back.join("Item.cs").display().to_string(), front.join("Item.cs").display().to_string()]);
    let by_path: Vec<String> = groups(&shell).into_iter().map(|(text, ..)| text).collect();
    assert_eq!(by_path, [format!("{} (2)", back.display()), format!("{} (1)", front.display())]);
}

/// Covers TASKLIST-038 and TASKLIST-042: a collapsed group shows only its row, with the number of its tasks, and Next Task passes over its tasks.
#[test]
fn toggle_group_when_a_group_is_collapsed_should_hide_its_tasks_and_pass_over_them() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let _window = shell.open_window();
    shell.run(GROUP_BY, &[("column", "project")]);

    // Act
    let outcome = shell.run(TOGGLE_GROUP, &[("group", "Shop.App")]);
    let collapsed = (shell.row_texts(), groups(&shell).first().cloned());
    shell.run("view.next-task", &[]);
    let next = shell.selected();
    shell.run(TOGGLE_GROUP, &[("group", "")]);
    shell.run("view.previous-task", &[]);
    let previous = shell.selected();
    shell.run(TOGGLE_GROUP, &[("group", "Shop.App")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let expected =
        ["Shop.App (4)", "Shop.Core (2)"].into_iter().chain(shop_tasks(0..1)).chain(shop_tasks(5..6)).chain(["No project (1)"]).chain(shop_tasks(6..7));
    assert_eq!(collapsed, (expected.map(str::to_owned).collect(), Some(("Shop.App (4)".to_owned(), "Shop.App".to_owned(), false))));
    assert_eq!(next, ["UnresolvedMergeConflict in the totals"], "the first task that is shown");
    assert_eq!(previous, ["UNDONE: cancel an order"], "before the first one shown comes the last one shown");
    assert_eq!(shell.row_texts().get(..2), Some(&["Shop.App (4)".to_owned(), "TODO: share the prices".to_owned()][..]), "expanded again");
}

/// Covers TASKLIST-038: the tasks of a group keep the sorting, and the groups keep their order.
#[test]
fn group_by_when_the_list_is_sorted_should_sort_the_tasks_inside_each_group() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let _window = shell.open_window();
    shell.run("task-list.sort", &[("column", "description"), ("direction", "down")]);

    // Act
    shell.run(GROUP_BY, &[("column", "project")]);

    // Assert
    assert_eq!(
        shell.row_texts(),
        [
            "Shop.App (4)",
            "TODO: share the prices",
            "TODO: greet the customer",
            "todo: empty the cart",
            "HACK the total is rounded here",
            "Shop.Core (2)",
            "UnresolvedMergeConflict in the totals",
            "UNDONE: cancel an order",
            "No project (1)",
            "TODO: write the sample",
        ]
    );
}

/// Covers TASKLIST-061: a group or a column that there is not is refused, and so is a missing argument. A group's row can be selected by its name.
#[test]
fn toggle_group_when_the_arguments_name_nothing_should_be_refused_with_a_message() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let _window = shell.open_window();
    shell.run(GROUP_BY, &[("column", "project")]);

    // Act
    let refused = [
        shell.run(TOGGLE_GROUP, &[("group", "Shop.Depot")]),
        shell.run(TOGGLE_GROUP, &[]),
        shell.run(GROUP_BY, &[("column", "line")]),
        shell.run(GROUP_BY, &[]),
        shell.run(SELECT, &[("group", "Shop.Depot")]),
    ];
    let selected = shell.run(SELECT, &[("group", "Shop.Core")]);

    // Assert
    assert!(refused.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { message } if !message.is_empty())), "{refused:?}");
    assert_eq!(selected, CommandOutcome::Completed);
    let selected_rows: Vec<String> = shell.rows().iter().filter(|row| row.get("isSelected") == Some(&json!(true))).map(|row| text_in(row, "text")).collect();
    assert_eq!(selected_rows, ["Shop.Core (2)"]);
    assert_eq!(shell.window_state("grouping"), json!("project"));
}
