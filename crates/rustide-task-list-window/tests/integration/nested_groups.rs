//! Integration tests for groups inside groups: their rows, their names for commands, where they are drawn, and what an agent gets of them (TASKLIST-038,
//! TASKLIST-061 to TASKLIST-065, TASKLIST-070).

use gpui::px;
use rustide_commands::CommandOutcome;
use rustide_theme::Theme;
use serde_json::{Value, json};

use crate::{
    harbor::{MARK, harbor, refusal, run_as_agent, without_name},
    task_list_shell::{SELECT, TaskListShell, bounds_of, double_click, heading_selector, row_selector, selector, shop, text_in},
};

/// Switches the groups by the column of the argument `column` on or off (TASKLIST-038).
const GROUP_BY: &str = "task-list.group-by";

/// Collapses or expands the group of the argument `group` (TASKLIST-038).
const TOGGLE_GROUP: &str = "task-list.toggle-group";

/// The setting with the columns of the groups (TASKLIST-070).
const GROUPING_SETTING: &str = "task-list.grouping";

/// The rows of [`shop`] by project and then by priority.
const BY_PROJECT_AND_PRIORITY: [&str; 14] = [
    "Shop.App (4)",
    "Normal (4)",
    "TODO: share the prices",
    "HACK the total is rounded here",
    "todo: empty the cart",
    "TODO: greet the customer",
    "Shop.Core (2)",
    "High (1)",
    "UnresolvedMergeConflict in the totals",
    "Normal (1)",
    "UNDONE: cancel an order",
    "No project (1)",
    "Normal (1)",
    "TODO: write the sample",
];

/// Returns the groups that the state gives: what commands call each, and its level.
fn groups(shell: &TaskListShell) -> Vec<(String, Value)> {
    let rows = shell.rows();
    let of_groups = rows.iter().filter(|row| text_in(row, "kind") == "group");
    of_groups.map(|row| (text_in(row, "group"), row.get("level").cloned().unwrap_or_default())).collect()
}

/// Covers TASKLIST-038, TASKLIST-062 and TASKLIST-070: a second column makes groups inside those of the first, in the order in which the two were chosen,
/// each with the number of all tasks in it, and the settings remember both.
#[test]
fn group_by_when_a_second_column_is_chosen_should_put_its_groups_inside_those_of_the_first() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let _window = shell.open_window();

    // Act
    let outcomes = [shell.run(GROUP_BY, &[("column", "project")]), shell.run(GROUP_BY, &[("column", "priority")])];
    let by_project_first = (shell.row_texts(), groups(&shell), shell.window_state("grouping"), shell.setting(GROUPING_SETTING));
    shell.run(GROUP_BY, &[("column", "project")]);
    shell.run(GROUP_BY, &[("column", "project")]);

    // Assert
    assert_eq!(outcomes, [CommandOutcome::Completed, CommandOutcome::Completed]);
    let named = [
        ("Shop.App", 0),
        ("Shop.App > Normal", 1),
        ("Shop.Core", 0),
        ("Shop.Core > High", 1),
        ("Shop.Core > Normal", 1),
        ("", 0),
        (" > Normal", 1),
    ];
    let expected = (
        BY_PROJECT_AND_PRIORITY.map(str::to_owned).to_vec(),
        named.map(|(group, level)| (group.to_owned(), json!(level))).to_vec(),
        json!("project-then-priority"),
        json!("project-then-priority"),
    );
    assert_eq!(by_project_first, expected);
    assert_eq!(shell.window_state("grouping"), json!("priority-then-project"), "a level that comes back is the innermost");
    assert_eq!(shell.row_texts().get(..4), Some(&["High (1)", "Shop.Core (1)", "UnresolvedMergeConflict in the totals", "Normal (6)"].map(str::to_owned)[..]));
}

/// Covers TASKLIST-038 and TASKLIST-061: a group inside another one is collapsed and selected by both names, a collapsed group hides the groups inside it,
/// which commands do not know then, and these keep whether they are collapsed.
#[test]
fn toggle_group_when_groups_stand_inside_each_other_should_collapse_only_the_one_that_is_named() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let _window = shell.open_window();
    shell.run(GROUP_BY, &[("column", "project")]);
    shell.run(GROUP_BY, &[("column", "priority")]);

    // Act
    let selected = shell.run(SELECT, &[("group", "Shop.Core > Normal")]);
    let inner = (shell.run(TOGGLE_GROUP, &[("group", "Shop.App > Normal")]), shell.row_texts());
    let outer = (shell.run(TOGGLE_GROUP, &[("group", "Shop.App")]), shell.row_texts());
    let hidden = shell.run(TOGGLE_GROUP, &[("group", "Shop.App > Normal")]);
    shell.run(TOGGLE_GROUP, &[("group", "Shop.App")]);

    // Assert
    assert_eq!((selected, &inner.0, &outer.0), (CommandOutcome::Completed, &CommandOutcome::Completed, &CommandOutcome::Completed));
    let without_the_tasks: Vec<&str> = BY_PROJECT_AND_PRIORITY.into_iter().take(2).chain(BY_PROJECT_AND_PRIORITY.into_iter().skip(6)).collect();
    let without_the_inner: Vec<&str> = BY_PROJECT_AND_PRIORITY.into_iter().take(1).chain(BY_PROJECT_AND_PRIORITY.into_iter().skip(6)).collect();
    assert_eq!(inner.1, without_the_tasks, "the groups Normal of the other projects stay expanded");
    assert_eq!(outer.1, without_the_inner);
    assert!(refusal(&hidden).contains("Shop.App > Normal"), "a group that has no row is not known: {hidden:?}");
    assert_eq!(shell.row_texts(), without_the_tasks, "the inner group is still collapsed");
    let rows = shell.rows();
    let selected_rows: Vec<String> = rows.iter().filter(|row| row.get("isSelected") == Some(&json!(true))).map(|row| text_in(row, "group")).collect();
    assert_eq!(selected_rows, ["Shop.Core > Normal"]);
}

/// Covers TASKLIST-038: a value of the setting that is no grouping counts as none.
#[test]
fn choose_setting_when_the_grouping_names_a_column_twice_should_group_by_nothing() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    for wrong in ["project-then-project", "line", ""] {
        // Act
        shell.choose_setting(GROUPING_SETTING, json!(wrong));

        // Assert
        assert_eq!((shell.window_state("grouping"), groups(&shell)), (Value::Null, Vec::new()), "{wrong:?}");
    }
}

/// Covers TASKLIST-038 and THEMEDARK-482: the name of a group begins at the left edge before every column, also while columns are hidden, a group inside
/// begins further right, and the headings and the tasks make room for the levels.
#[test]
fn render_when_groups_stand_inside_each_other_should_draw_their_names_before_the_columns() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();
    let list_left = bounds_of(&mut window, row_selector(0)).left();
    let name_of = |row: usize| selector(format!("task-list-row-{row}-priority-text"));
    let mut columns_begin = |shell: &TaskListShell| {
        shell.settle();
        window.run_until_parked();
        [heading_selector("priority"), heading_selector("description")].map(|heading| bounds_of(&mut window, heading).left() - list_left)
    };

    // Act
    let without = columns_begin(&shell);
    shell.run(GROUP_BY, &[("column", "project")]);
    let with_one = columns_begin(&shell);
    shell.run(GROUP_BY, &[("column", "priority")]);
    let with_two = columns_begin(&shell);
    let names = [0, 1].map(|row| bounds_of(&mut window, name_of(row)).left() - list_left);
    shell.run("task-list.toggle-column", &[("column", "priority")]);
    window.run_until_parked();
    let name_without_the_column = bounds_of(&mut window, name_of(0)).left() - list_left;
    double_click(&mut window, row_selector(0));
    shell.settle();

    // Assert
    let metrics = Theme::dark().metrics;
    let (room, step) = (px(metrics.list_nested_columns_left.get()), px(metrics.list_level_indent.get()));
    assert_eq!(with_one, without.map(|left| left + room));
    assert_eq!(with_two, without.map(|left| left + room + step));
    let name_left = px(metrics.list_nested_expander_left.get()) + px(metrics.icon_size.get());
    assert_eq!(names, [name_left, name_left + step]);
    assert!(name_left < with_one[0], "the name begins before the first column");
    assert_eq!(name_without_the_column, name_left);
    assert_eq!(shell.row_texts().get(..2), Some(&["Shop.App (4)", "Shop.Core (2)"].map(str::to_owned)[..]), "a double click on the name collapses it");
}

/// Covers TASKLIST-038, TASKLIST-063 and TASKLIST-065: an agent groups by two columns, reads the groups with the numbers of the tasks that automation
/// gives, and is told of a group inside another one without such a task what it is told of a name that is not known.
#[test]
fn group_by_when_an_agent_groups_by_two_columns_should_tell_it_of_the_tasks_that_are_given_only() {
    // Arrange
    let files = harbor();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let _window = shell.open_window();

    // Act
    let outcomes = ["project", "priority"].map(|column| run_as_agent(&shell, GROUP_BY, &[("column", column)]));
    let (rows, grouping) = (shell.row_texts(), shell.window_state("grouping"));
    let refused = ["Harbor.Locks > High", "Harbor.Locks > Highest", "Harbor.Boats > High"]
        .map(|name| without_name(&refusal(&run_as_agent(&shell, TOGGLE_GROUP, &[("group", name)])), name));
    let toggled = run_as_agent(&shell, TOGGLE_GROUP, &[("group", "Harbor.Boats > Normal")]);

    // Assert
    assert_eq!(outcomes, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert_eq!(grouping, json!("project-then-priority"));
    let expected = [
        "Harbor.Boats (3)",
        "Normal (3)",
        "TODO: paint the ferry",
        "HACK: the horn is stuck",
        "UNDONE: fuel the tug",
        "Harbor.Cranes (1)",
        "Normal (1)",
        "TODO: test the crane",
        "No project (1)",
        "Normal (1)",
        "TODO: read the tide table",
    ];
    assert_eq!(rows, expected);
    assert!(refused.iter().all(|message| !message.is_empty() && Some(message) == refused.first()), "{refused:?}");
    assert_eq!(toggled, CommandOutcome::Completed);
    assert_eq!(shell.row_texts().get(..3), Some(&["Harbor.Boats (3)", "Normal (3)", "Harbor.Cranes (1)"].map(str::to_owned)[..]));
    assert!(!shell.window_state("rows").to_string().contains(MARK));
}
