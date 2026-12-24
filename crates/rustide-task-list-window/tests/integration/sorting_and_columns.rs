//! Integration tests for sorting and for the columns (TASKLIST-003, TASKLIST-031 to TASKLIST-034).

use gpui::{Modifiers, MouseButton, Pixels, VisualTestContext, point, px};
use rustide_commands::CommandOutcome;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::task_list_shell::{SHOP_TASKS, TaskListShell, bounds_of, heading_selector, shop};

/// Sorts by the column of the argument `column`, in the direction of the argument `direction` (TASKLIST-031).
const SORT: &str = "task-list.sort";

/// Shows or hides the column of the argument `column` (TASKLIST-033).
const TOGGLE_COLUMN: &str = "task-list.toggle-column";

/// Lock column widths (TASKLIST-034).
const LOCK: &str = "task-list.lock-column-widths";

/// The setting with the arrangement of the columns (TASKLIST-070).
const COLUMNS_SETTING: &str = "task-list.columns";

/// Returns a solution with one file whose tasks stand in the lines 2, 10 and 11, with the priorities Low, High and Normal.
fn priorities() -> SolutionOnDisk {
    let mut files = SolutionOnDisk::new();
    files.write("Shop/Depot/Shelf.cs", format!("\n// LATER: b\n{}// URGENT: C\n// TODO: a\n", "\n".repeat(7)));
    files.add_project("Depot", &["Shop/Depot/Shelf.cs"]);
    files
}

/// Returns the shell with the solution of [`priorities`], its tokens and its window, which has to stay open.
fn priorities_shown(files: &SolutionOnDisk) -> Result<(TaskListShell, VisualTestContext), String> {
    let mut shell = TaskListShell::new(files)?;
    shell.choose_setting(
        "task-list.tokens",
        json!([{ "name": "LATER", "priority": "low" }, { "name": "URGENT", "priority": "high" }, { "name": "TODO", "priority": "normal" }]),
    );
    let window = shell.open_window();
    Ok((shell, window))
}

/// Covers TASKLIST-031: texts sort without regard to capitals, lines as numbers and the priority as High, Normal, Low, upwards and downwards, and the
/// direction none puts the order of the list back.
#[test]
fn sort_when_a_column_and_a_direction_are_given_should_order_the_rows_by_it() {
    // Arrange
    let files = priorities();
    let (shell, _window) = priorities_shown(&files).expect("the shell can be set up");
    let sorted = |column: &str, direction: &str| {
        let outcome = shell.run(SORT, &[("column", column), ("direction", direction)]);
        (outcome, shell.row_texts(), shell.window_state("sorting"))
    };

    // Act
    let by_description = sorted("description", "up");
    let by_line_down = sorted("line", "down");
    let by_priority = sorted("priority", "up");
    let by_priority_down = sorted("priority", "down");
    let unsorted = (shell.run(SORT, &[("direction", "none")]), shell.row_texts(), shell.window_state("sorting"));

    // Assert
    let in_order = |tasks: [&str; 3], column: &str, direction: &str| {
        (CommandOutcome::Completed, tasks.map(str::to_owned).to_vec(), json!({ "column": column, "direction": direction }))
    };
    assert_eq!(by_description, in_order(["LATER: b", "TODO: a", "URGENT: C"], "description", "up"));
    assert_eq!(by_line_down, in_order(["TODO: a", "URGENT: C", "LATER: b"], "line", "down"), "11, 10, 2: lines are numbers");
    assert_eq!(by_priority, in_order(["URGENT: C", "TODO: a", "LATER: b"], "priority", "up"));
    assert_eq!(by_priority_down, in_order(["LATER: b", "TODO: a", "URGENT: C"], "priority", "down"));
    assert_eq!(
        unsorted,
        (CommandOutcome::Completed, vec!["URGENT: C".to_owned(), "TODO: a".to_owned(), "LATER: b".to_owned()], Value::Null),
        "the order of the list is by priority"
    );
}

/// Covers TASKLIST-031: what is equal in the sorted column keeps the order of the list, in both directions.
#[test]
fn sort_when_tasks_are_equal_in_the_column_should_keep_their_order() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let _window = shell.open_window();

    // Act
    shell.run(SORT, &[("column", "project"), ("direction", "down")]);

    // Assert
    let expected: Vec<&str> =
        [SHOP_TASKS.get(..1), SHOP_TASKS.get(5..6), SHOP_TASKS.get(1..5), SHOP_TASKS.get(6..7)].into_iter().flatten().flatten().copied().collect();
    assert_eq!(shell.row_texts(), expected, "the projects stand backwards, the tasks of each as before; no project is the empty text");
}

/// Covers TASKLIST-061: a column or a direction that there is not is refused, and so is a direction without its column.
#[test]
fn sort_when_the_arguments_name_nothing_should_be_refused_with_a_message() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    // Act
    let refused = [
        shell.run(SORT, &[("column", "severity"), ("direction", "up")]),
        shell.run(SORT, &[("column", "line"), ("direction", "sideways")]),
        shell.run(SORT, &[("column", "line")]),
        shell.run(SORT, &[("direction", "up")]),
        shell.run(SORT, &[("column", "project-rank"), ("direction", "up")]),
    ];

    // Assert
    assert!(refused.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { message } if !message.is_empty())), "{refused:?}");
    assert_eq!(shell.window_state("sorting"), Value::Null);
}

/// Covers TASKLIST-003 and TASKLIST-033: the columns shown at first, and showing and hiding each of them, which the settings remember.
#[test]
fn toggle_column_when_run_for_each_column_should_show_the_hidden_ones_and_hide_the_shown_ones() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let _window = shell.open_window();
    let at_first = shell.columns();
    let all = ["priority", "description", "project", "path", "file", "line", "column"];

    // Act
    let outcomes = all.map(|column| shell.run(TOGGLE_COLUMN, &[("column", column)]));
    let toggled = shell.columns();
    let cells = (shell.cells("path").first().cloned(), shell.cells("column").first().cloned());
    let refused = [shell.run(TOGGLE_COLUMN, &[("column", "severity")]), shell.run(TOGGLE_COLUMN, &[]), shell.run(TOGGLE_COLUMN, &[("column", "project-rank")])];

    // Assert
    assert_eq!(at_first, ["priority", "description", "project", "file", "line"]);
    assert_eq!(outcomes, [(); 7].map(|()| CommandOutcome::Completed));
    assert_eq!(toggled, ["path", "column"]);
    assert_eq!(cells, (Some(files.path("Shop/Shop.Core").display().to_string()), Some("8".to_owned())));
    assert!(refused.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { message } if !message.is_empty())), "{refused:?}");
    assert!(shell.setting(COLUMNS_SETTING).is_object(), "the arrangement is a setting: {}", shell.setting(COLUMNS_SETTING));
}

/// Covers TASKLIST-003 and AGENTS.md rule 30: the column Project Rank is not there yet, and its command says so.
#[test]
fn show_project_rank_when_run_should_say_that_it_is_not_implemented() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    // Act
    let outcome = shell.run("task-list.show-project-rank", &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::NotImplemented { .. }), "{outcome:?}");
    assert_eq!(shell.columns(), ["priority", "description", "project", "file", "line"]);
}

/// Covers TASKLIST-034 and TASKLIST-070: Lock column widths switches the lock on and off, and the settings remember it.
#[test]
fn lock_column_widths_when_run_twice_should_lock_and_unlock_the_widths() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let lock_row = || {
        let menu = shell.window_state("contextMenu");
        menu.as_array().and_then(|rows| rows.iter().find(|row| row.get("command") == Some(&json!(LOCK)))).and_then(|row| row.get("isChecked")).cloned()
    };
    let before = (lock_row(), shell.setting(COLUMNS_SETTING));

    // Act
    let locked = (shell.run(LOCK, &[]), lock_row(), shell.setting(COLUMNS_SETTING));
    let unlocked = (shell.run(LOCK, &[]), lock_row());

    // Assert
    assert_eq!(before.0, Some(json!(false)));
    assert_eq!((locked.0, locked.1), (CommandOutcome::Completed, Some(json!(true))));
    assert_ne!(locked.2, before.1, "the lock is part of the setting");
    assert_eq!(unlocked, (CommandOutcome::Completed, Some(json!(false))));
}

/// Drags the line between the headings of Description and Project `distance` pixels to the right, or to the left when that is negative, and returns how far
/// it went.
fn drag_line(shell: &TaskListShell, window: &mut VisualTestContext, distance: f32) -> Pixels {
    let before = bounds_of(window, heading_selector("project"));
    // The line is where Project begins. Nobody hits its one pixel, so it can be taken a little beside it too.
    let start = point(before.left() - px(2.0), before.center().y);
    window.simulate_mouse_move(start, None, Modifiers::none());
    window.simulate_mouse_down(start, MouseButton::Left, Modifiers::none());
    for share in [0.2, 0.6, 1.0] {
        window.simulate_mouse_move(start + point(px(distance * share), px(0.0)), MouseButton::Left, Modifiers::none());
    }
    window.simulate_mouse_up(start + point(px(distance), px(0.0)), MouseButton::Left, Modifiers::none());
    shell.settle();
    bounds_of(window, heading_selector("project")).left() - before.left()
}

/// Covers TASKLIST-032, TASKLIST-034 and TASKLIST-070: the line between two headings can be dragged, the setting takes the new width, and with Lock column
/// widths the line stays where it is.
#[test]
fn drag_when_the_line_between_two_headings_is_dragged_should_change_the_width_unless_the_widths_are_locked() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();
    let before = shell.setting(COLUMNS_SETTING);

    // Act
    let while_free = drag_line(&shell, &mut window, -40.0);
    let after_dragging = shell.setting(COLUMNS_SETTING);
    let locked = shell.run(LOCK, &[]);
    shell.settle();
    let while_locked = drag_line(&shell, &mut window, -40.0);
    let after_locked_dragging = shell.setting(COLUMNS_SETTING);
    shell.run(LOCK, &[]);

    // Assert
    assert!((while_free + px(40.0)).abs() < px(3.0), "the line went {while_free:?}");
    assert_ne!(after_dragging, before, "the widths are part of the setting");
    assert_eq!((locked, while_locked), (CommandOutcome::Completed, px(0.0)));
    assert_eq!(after_locked_dragging.get("widths"), after_dragging.get("widths"), "{after_locked_dragging}");
}
