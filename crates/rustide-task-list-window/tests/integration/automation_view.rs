//! Integration tests for what automation reads of the Task List beside the tasks themselves: the rows that the state of the window gives, Copy in its
//! context menu, the navigation history, and the status bar after a person's command (TASKLIST-072 to TASKLIST-075).

use std::ops::RangeInclusive;

use rustide_commands::CommandOutcome;
use rustide_user_interface::StatePart;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::{
    harbor::{COPY, ClosedFiles, NEXT, NO_TASK_SHOWN, PREVIOUS, copied_descriptions, drawn_rows, given_ids, harbor, harbor_with, run_as_agent},
    task_list_shell::{SELECT, SHOW, TaskListShell, click, double_click, row_selector, text_in},
};

/// How many tasks of [`long_pier`] automation gives: more than the state of the window gives rows.
const GIVEN_COUNT: usize = 260;

/// How many tasks of [`long_pier`] automation does not give.
const OTHER_COUNT: usize = 60;

/// Returns a solution with one project of two files, each with a task on every line: the planks, which are open to agents, and the piles, which lie outside
/// the solution's folder.
///
/// ```text
/// Shop/Pier/Planks.cs   lines 1 to 260: TODO: plank 001 to TODO: plank 260
/// Outside/Piles.cs      lines 1 to 60: TODO: zebra pile 001 to TODO: zebra pile 060
/// ```
fn long_pier() -> SolutionOnDisk {
    let lines = |count: usize, said: &str| (1..=count).map(|number| format!("// TODO: {said} {number:03}\n")).collect::<Vec<String>>().concat();
    let mut files = SolutionOnDisk::new();
    files.write("Shop/Pier/Planks.cs", lines(GIVEN_COUNT, "plank"));
    files.write("Outside/Piles.cs", lines(OTHER_COUNT, "zebra pile"));
    files.add_project("Pier", &["Outside/Piles.cs", "Shop/Pier/Planks.cs"]);
    files
}

/// Returns what the task of the plank `number` of [`long_pier`] says.
fn plank(number: usize) -> String {
    format!("TODO: plank {number:03}")
}

/// Returns what the tasks of the planks `numbers` of [`long_pier`] say.
fn planks(numbers: RangeInclusive<usize>) -> Vec<String> {
    numbers.map(plank).collect()
}

/// Returns what the state of the window gives of its rows: what each says, how many rows the list has, and the position of the first one given.
fn rows_given(shell: &TaskListShell) -> (Vec<String>, Value, Value) {
    (shell.row_texts(), shell.window_state("rowCount"), shell.window_state("firstRow"))
}

/// Returns whether the context menu in the state of the window shows Copy as enabled, or `None` when it has no such row.
fn is_copy_enabled_in_state(shell: &TaskListShell) -> Option<bool> {
    let menu = shell.window_state("contextMenu");
    menu.as_array()?.iter().find(|row| text_in(row, "command") == COPY)?.get("isEnabled")?.as_bool()
}

/// Returns the item of each place of the Task List's window in the navigation history, as its state lists them.
fn items_of_window_places(shell: &TaskListShell) -> Vec<Value> {
    let history = shell.state("shell.navigation-history");
    let rows = history.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    rows.iter().filter(|row| text_in(row, "toolWindow") == "task-list").map(|row| row.get("selectedItem").cloned().unwrap_or_default()).collect()
}

/// Covers TASKLIST-072: of a list with more rows than the state gives, the state gives the first 200 of the tasks given and says how many there are,
/// whatever a main window has room for. When the row selected last stands further down, the rows end with it.
#[test]
fn window_state_when_the_tasks_given_are_more_than_the_state_gives_should_give_the_first_rows_or_those_that_end_with_the_row_selected_last() {
    // Arrange
    let files = long_pier();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();
    let drawn = drawn_rows(&mut window);
    let far_down = shell.id_of(&plank(250));

    // Act
    let at_first = rows_given(&shell);
    let selecting = run_as_agent(&shell, SELECT, &[("entry", &far_down)]);
    let with_a_row_far_down = rows_given(&shell);
    let unselecting = run_as_agent(&shell, SELECT, &[("entry", &far_down), ("selection", "toggle")]);

    // Assert
    assert!(drawn > 0 && drawn < StatePart::DEFAULT_COUNT, "the window has room for fewer rows than the state gives: {drawn}");
    assert_eq!(at_first, (planks(1..=200), json!(GIVEN_COUNT), json!(0)));
    assert_eq!((selecting, unselecting), (CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(with_a_row_far_down, (planks(51..=250), json!(GIVEN_COUNT), json!(50)), "the rows end with the row selected last");
    assert_eq!(rows_given(&shell), at_first, "with nothing selected the rows begin at the top again");
}

/// Covers TASKLIST-072: the state gives the same rows whether a main window draws the list or none does, and none while the window is hidden, when it
/// still says how many there are.
#[test]
fn window_state_when_no_main_window_draws_the_list_should_give_the_rows_that_it_gives_with_one() {
    // Arrange
    let given_with = |has_window: bool| {
        let files = long_pier();
        let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
        let _window = has_window.then(|| shell.open_window());
        let shown = run_as_agent(&shell, SHOW, &[]);
        let while_shown = rows_given(&shell);
        shell.run("window.close-tool-window", &[("toolWindow", "task-list")]);
        (shown, while_shown, rows_given(&shell))
    };

    // Act
    let (without_a_window, with_a_window) = (given_with(false), given_with(true));

    // Assert
    let expected = (CommandOutcome::Completed, (planks(1..=200), json!(GIVEN_COUNT), json!(0)), (Vec::new(), json!(GIVEN_COUNT), json!(0)));
    assert_eq!(without_a_window, expected);
    assert_eq!(with_a_window, expected);
}

/// Covers TASKLIST-073: in the context menu of the state, Copy is enabled only while a task that automation gives is selected, while a person's own Copy
/// goes by every selected task.
#[test]
fn window_state_when_a_person_selects_only_tasks_that_are_not_given_should_show_copy_as_disabled() {
    // Arrange
    let files = harbor();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();
    let marks = |read: &TaskListShell| (is_copy_enabled_in_state(read), read.is_enabled(COPY));

    // Act
    let with_nothing_selected = marks(&shell);
    click(&mut window, row_selector(5));
    shell.run(COPY, &[]);
    let (with_another_task, copied_by_the_person) = (marks(&shell), copied_descriptions(&shell));
    click(&mut window, row_selector(0));
    let with_a_task_given = marks(&shell);

    // Assert
    assert_eq!(with_nothing_selected, (Some(false), false));
    assert_eq!(copied_by_the_person, ["HACK: the zebra safe is open"], "the person has selected a task that automation does not give");
    assert_eq!(with_another_task, (Some(false), true), "the person can copy the task, and the state does not say so");
    assert_eq!(with_a_task_given, (Some(true), true));
}

/// Covers TASKLIST-074: when a person goes to a task that automation does not give, the navigation history records the window without a task, so that
/// its state holds no id of such a task. Going back shows the window and leaves the selection as it is. A task that is given is recorded as before.
#[test]
fn navigation_history_when_a_person_goes_to_a_task_that_is_not_given_should_record_the_window_without_a_task() {
    // Arrange
    let files = harbor();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();
    let ferry = shell.id_of("TODO: paint the ferry");

    // Act
    double_click(&mut window, row_selector(5));
    shell.settle();
    let after_another_task = items_of_window_places(&shell);
    let going_back = shell.run("view.navigate-backward", &[]);
    window.run_until_parked();
    shell.run(COPY, &[]);
    let back_in_the_window = (shell.state("shell.docking").get("active").cloned(), copied_descriptions(&shell));
    double_click(&mut window, row_selector(0));
    shell.settle();
    let after_a_task_given = items_of_window_places(&shell);

    // Assert
    let ids = given_ids(&shell);
    assert!(!after_another_task.is_empty() && after_another_task.iter().all(Value::is_null), "the window is recorded without a task: {after_another_task:?}");
    assert_eq!(going_back, CommandOutcome::Completed);
    assert_eq!(back_in_the_window, (Some(json!("task-list")), vec!["HACK: the zebra safe is open".to_owned()]), "the person's task is still selected");
    assert!(after_a_task_given.contains(&json!(ferry)), "a task that is given is recorded with the window: {after_a_task_given:?}");
    let is_given = |item: &Value| item.is_null() || item.as_str().is_some_and(|id| ids.iter().any(|given| given == id));
    assert!(after_a_task_given.iter().all(is_given), "the history holds the id of no other task: {after_a_task_given:?}");
}

/// Covers TASKLIST-075 with TASKLIST-042: a person's Next Task and Previous Task that find no task say so in the status bar only while automation gives
/// every task. While files are left out, also files without a task, the status bar stays as it is, and an agent's command still says the sentence.
#[test]
fn next_task_when_a_person_runs_it_while_files_are_left_out_should_leave_the_status_bar_as_it_is() {
    for (closed, is_said) in [(ClosedFiles::Tasks, false), (ClosedFiles::NoTasks, false), (ClosedFiles::NotHeld, true)] {
        // Arrange
        let files = harbor_with(closed);
        let shell = TaskListShell::shown(&files).expect("the shell can be set up");
        shell.run("task-list.search", &[("text", "no task says this")]);
        let before = shell.status();

        for command in [NEXT, PREVIOUS] {
            // Act
            let outcome = shell.run(command, &[]);

            // Assert
            let expected = if is_said { NO_TASK_SHOWN.to_owned() } else { before.clone() };
            assert_eq!((outcome, shell.status()), (CommandOutcome::Completed, expected), "{closed:?}, {command}");
            assert_eq!((shell.selected(), shell.caret()), (Vec::new(), None), "{closed:?}, {command}");
        }
        assert_ne!(before, NO_TASK_SHOWN, "{closed:?}");
        let of_an_agent = (run_as_agent(&shell, NEXT, &[]), shell.status());
        assert_eq!(of_an_agent, (CommandOutcome::Completed, NO_TASK_SHOWN.to_owned()), "{closed:?}: an agent's command goes by the tasks given");
    }
}
