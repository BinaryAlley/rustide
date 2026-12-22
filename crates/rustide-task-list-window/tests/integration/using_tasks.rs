//! Integration tests for selecting tasks, going to them and copying them (TASKLIST-040 to TASKLIST-043, TASKLIST-061).

use std::fs;

use rustide_commands::CommandOutcome;
use serde_json::json;

use crate::task_list_shell::{OPEN, SELECT, SHOP_TASKS, TaskListShell, shop, text_in};

/// Goes to the next task (TASKLIST-042).
const NEXT: &str = "view.next-task";

/// Goes to the previous task (TASKLIST-042).
const PREVIOUS: &str = "view.previous-task";

/// Copies the selected tasks (TASKLIST-043).
const COPY: &str = "task-list.copy";

/// Returns what a failed command said, or an empty text for any other outcome.
fn refusal(outcome: &CommandOutcome) -> String {
    match outcome {
        CommandOutcome::Failed { message } => message.clone(),
        CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown => String::new(),
    }
}

/// Returns the text on the clipboard.
fn copied(shell: &TaskListShell) -> String {
    shell.context.read_from_clipboard().and_then(|item| item.text()).unwrap_or_default()
}

/// Covers TASKLIST-040 and TASKLIST-061: selecting one task, adding and removing others, and a range.
#[test]
fn select_entry_when_each_way_of_selecting_is_used_should_select_as_a_click_with_that_key_does() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let [first, second, third, fourth] = [0, 1, 2, 3].map(|index| SHOP_TASKS.get(index).copied().unwrap_or_default());

    // Act
    let alone = (shell.select(second, "only"), shell.selected());
    let without_selection = (shell.run(SELECT, &[("entry", &shell.id_of(first))]), shell.selected());
    let added = (shell.select(third, "toggle"), shell.selected());
    let removed = (shell.select(first, "toggle"), shell.selected());
    let range = (shell.select(fourth, "only"), shell.select(second, "range"), shell.selected());

    // Assert
    assert_eq!(alone, (CommandOutcome::Completed, vec![second.to_owned()]));
    assert_eq!(without_selection, (CommandOutcome::Completed, vec![first.to_owned()]), "only is meant when the argument is left out");
    assert_eq!(added.1, [first, third]);
    assert_eq!(removed.1, [third]);
    assert_eq!(range.2, [second, third, fourth]);
}

/// Covers TASKLIST-061: an id that no task has, a way of selecting that there is not, a group while the tasks are in none, a task together with a group, and
/// a missing argument are refused with a message.
#[test]
fn select_entry_when_the_arguments_name_nothing_should_be_refused_with_a_message() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    shell.select("TODO: greet the customer", "only");
    let id = shell.id_of("TODO: share the prices");

    // Act
    let refusals = [
        shell.run(SELECT, &[("entry", "987654321")]),
        shell.run(SELECT, &[("entry", "the first")]),
        shell.run(SELECT, &[]),
        shell.run(SELECT, &[("entry", &id), ("selection", "all")]),
        shell.run(SELECT, &[("group", "Shop.App")]),
        shell.run(SELECT, &[("entry", &id), ("group", "Shop.App")]),
        shell.run(OPEN, &[("entry", "987654321")]),
        shell.run(OPEN, &[]),
    ]
    .map(|outcome| refusal(&outcome));

    // Assert
    assert!(refusals.iter().all(|message| !message.is_empty()), "{refusals:?}");
    assert!(refusals.first().is_some_and(|message| message.contains("987654321")), "{refusals:?}");
    assert_eq!(shell.selected(), ["TODO: greet the customer"], "a refused command selects nothing");
}

/// Covers TASKLIST-040 and TASKLIST-041: a task that the search hides cannot be selected, and the command says why. Going to it by its id still works, and
/// selects nothing.
#[test]
fn select_entry_when_the_task_is_hidden_should_be_refused_and_going_to_it_should_select_nothing() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let hidden = shell.id_of("TODO: greet the customer");
    shell.run("task-list.search", &[("text", "cart")]);
    shell.select("todo: empty the cart", "only");

    // Act
    let selected = shell.run(SELECT, &[("entry", &hidden)]);
    let gone_to = shell.run(OPEN, &[("entry", &hidden)]);
    shell.settle();

    // Assert
    assert!(refusal(&selected).contains(&hidden), "the refusal names the task: {selected:?}");
    assert_eq!(gone_to, CommandOutcome::Completed);
    assert_eq!(shell.caret(), Some((files.path("Shop/Shop.App/Program.cs"), 23)));
    assert_eq!(shell.selected(), ["todo: empty the cart"], "what is selected stays");
}

/// Covers TASKLIST-041: going to a task opens its file with the caret before the token and selects the task.
#[test]
fn open_entry_when_the_file_is_not_open_should_open_it_with_the_caret_before_the_token() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    // Act
    let outcome = shell.go_to("TODO: greet the customer");

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.caret(), Some((files.path("Shop/Shop.App/Program.cs"), 23)));
    assert_eq!(shell.selected(), ["TODO: greet the customer"]);
}

/// Covers TASKLIST-041: the document of a file that is gone opens and says why the file could not be read, and has no caret.
#[test]
fn open_entry_when_the_file_is_gone_should_open_the_document_that_says_why() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    fs::remove_file(files.path("Shop/Shop.App/Program.cs")).expect("the test wrote the file");

    // Act
    let outcome = shell.go_to("TODO: greet the customer");

    // Assert
    let document = shell.active_document();
    assert_eq!((outcome, shell.caret()), (CommandOutcome::Completed, None));
    assert_eq!(text_in(&document, "status"), "failed");
    assert!(text_in(&document, "error").contains("Program.cs"), "the document says which file could not be read: {document}");
    assert_eq!(shell.selected(), ["TODO: greet the customer"], "the task is selected all the same");
}

/// Covers TASKLIST-042: Next Task takes the first task without a selection, the one after the selected one otherwise, and begins again after the last; it
/// goes to the task.
#[test]
fn next_task_when_run_again_and_again_should_go_through_the_tasks_and_begin_again() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    // Act
    let first = (shell.run(NEXT, &[]), shell.selected(), shell.caret());
    let second = (shell.run(NEXT, &[]), shell.selected());
    shell.select("TODO: write the sample", "only");
    let after_the_last = (shell.run(NEXT, &[]), shell.selected());

    // Assert
    assert_eq!(first, (CommandOutcome::Completed, vec!["TODO: share the prices".to_owned()], Some((files.path("Outside/Shared.cs"), 3))));
    assert_eq!(second, (CommandOutcome::Completed, vec!["HACK the total is rounded here".to_owned()]));
    assert_eq!(after_the_last.1, ["TODO: share the prices"]);
}

/// Covers TASKLIST-042: Previous Task takes the last task without a selection, the one before the selected one otherwise, and begins again before the first.
#[test]
fn previous_task_when_run_again_and_again_should_go_backwards_and_begin_again() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    // Act
    let last = (shell.run(PREVIOUS, &[]), shell.selected(), shell.caret());
    let before = (shell.run(PREVIOUS, &[]), shell.selected());
    shell.select("TODO: share the prices", "only");
    let before_the_first = (shell.run(PREVIOUS, &[]), shell.selected());

    // Assert
    assert_eq!(last, (CommandOutcome::Completed, vec!["TODO: write the sample".to_owned()], Some((files.path("Shop/docs/Sample.cs"), 3))));
    assert_eq!(before.1, ["UnresolvedMergeConflict in the totals"]);
    assert_eq!(before_the_first.1, ["TODO: write the sample"]);
}

/// Covers TASKLIST-042: the order is the one shown, so the search and the sorting count.
#[test]
fn next_task_when_the_list_is_searched_and_sorted_should_go_in_the_order_shown() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    shell.run("task-list.search", &[("text", "the")]);
    shell.run("task-list.sort", &[("column", "description"), ("direction", "down")]);

    // Act
    let visited: Vec<Vec<String>> = (0..3)
        .map(|_| {
            shell.run(NEXT, &[]);
            shell.selected()
        })
        .collect();

    // Assert
    assert_eq!(visited, [["UnresolvedMergeConflict in the totals"], ["TODO: write the sample"], ["TODO: share the prices"]], "capitals do not count");
}

/// Covers TASKLIST-042: when no task is shown nothing happens, and the status bar says so.
#[test]
fn next_task_when_no_task_is_shown_should_say_so_in_the_status_bar() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    shell.run("task-list.search", &[("text", "no task says this")]);

    for command in [NEXT, PREVIOUS] {
        // Act
        let outcome = shell.run(command, &[]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        assert_eq!(shell.status(), "The Task List shows no task.", "{command}");
        assert_eq!((shell.selected(), shell.caret()), (Vec::new(), None), "{command}");
    }
}

/// Covers TASKLIST-043: Copy writes a line for each selected task in the order shown, with the cells of the columns shown and tabs between them, the
/// priority as its word.
#[test]
fn copy_when_tasks_are_selected_should_write_a_line_for_each_with_the_cells_shown() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    shell.select("UnresolvedMergeConflict in the totals", "only");
    shell.select("TODO: share the prices", "toggle");

    // Act
    let outcome = shell.run(COPY, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    let lines: Vec<String> = copied(&shell).lines().map(str::to_owned).collect();
    assert_eq!(lines, ["Normal\tTODO: share the prices\tShop.App\tShared.cs\t1", "High\tUnresolvedMergeConflict in the totals\tShop.Core\tOrders.cs\t4"]);
}

/// Covers TASKLIST-043 and TASKLIST-033: Copy writes the cells of the columns that are shown now.
#[test]
fn copy_when_columns_were_hidden_and_shown_should_write_the_cells_of_those_shown() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    for column in ["priority", "project", "column", "path"] {
        shell.run("task-list.toggle-column", &[("column", column)]);
    }
    shell.select("todo: empty the cart", "only");

    // Act
    shell.run(COPY, &[]);

    // Assert
    let folder = files.path("Shop/Shop.App").display().to_string();
    assert_eq!(copied(&shell).trim_end(), format!("todo: empty the cart\t{folder}\tCart.cs\t3\t4"));
}

/// Covers TASKLIST-043: Copy is disabled while no task is selected.
#[test]
fn copy_when_no_task_is_selected_should_be_disabled() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    // Act
    let before = (shell.is_enabled(COPY), shell.run(COPY, &[]));
    shell.select("todo: empty the cart", "only");
    let with_selection = shell.is_enabled(COPY);

    // Assert
    assert!(!before.0 && !refusal(&before.1).is_empty(), "{before:?}");
    assert!(with_selection);
    assert_eq!(json!(copied(&shell)), json!(""), "a disabled command writes nothing");
}
