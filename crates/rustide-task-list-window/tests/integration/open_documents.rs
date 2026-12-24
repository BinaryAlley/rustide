//! Integration tests for the tasks of open documents (TASKLIST-021, TASKLIST-022, TASKLIST-041).

use std::fs;

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::task_list_shell::{SHOP_TASKS, TaskListShell, shop, text_in};

/// The text of the file `Program.cs` of the sample.
const PROGRAM: &str = "class Program {\n    // TODO: greet the customer\n}\n";

/// Returns the line of the task of `shell` that says `description`, or null.
fn line_of(shell: &TaskListShell, description: &str) -> Value {
    let task = shell.tasks().into_iter().find(|task| text_in(task, "description") == description);
    task.and_then(|task| task.get("line").cloned()).unwrap_or_default()
}

/// Covers TASKLIST-021: an open document counts as it is, so a task that was typed is listed before the document is saved.
#[test]
fn edit_when_a_task_is_typed_into_a_document_should_list_it_before_the_document_is_saved() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let program = files.path("Shop/Shop.App/Program.cs");
    shell.open(&program);

    // Act
    shell.edit(&program, (0, 0), "// HACK: typed just now\n");
    shell.settle();

    // Assert
    assert_eq!(shell.descriptions().get(4..6), Some(&["HACK: typed just now".to_owned(), "TODO: greet the customer".to_owned()][..]));
    assert_eq!((line_of(&shell, "HACK: typed just now"), line_of(&shell, "TODO: greet the customer")), (json!(1), json!(3)));
    assert_eq!(fs::read_to_string(&program).expect("the test wrote the file"), PROGRAM, "the list changes no file (TASKLIST-039)");
}

/// Covers TASKLIST-021 and TASKLIST-061: until the document is looked through again, its tasks stay on their lines, moved with the edits, and a task keeps
/// its id when its line moves.
#[test]
fn edit_when_lines_are_typed_above_a_task_should_move_it_at_once_and_keep_its_id() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let program = files.path("Shop/Shop.App/Program.cs");
    shell.open(&program);
    let id = shell.id_of("TODO: greet the customer");

    // Act
    shell.edit(&program, (0, 0), "\n\n");
    shell.context.run_until_parked();
    let at_once = (line_of(&shell, "TODO: greet the customer"), shell.entries_field("isLooking"), shell.id_of("TODO: greet the customer"));
    shell.settle();

    // Assert
    assert_eq!(at_once, (json!(4), json!(true), id.clone()), "the document is looked through again a moment after the last key");
    assert_eq!((line_of(&shell, "TODO: greet the customer"), shell.entries_field("isLooking")), (json!(4), json!(false)));
    assert_eq!(shell.id_of("TODO: greet the customer"), id);
    assert_eq!(shell.descriptions(), SHOP_TASKS);
}

/// Covers TASKLIST-041: going to a task of a document with unsaved changes goes to the token's place in the text as it is now.
#[test]
fn open_entry_when_the_document_was_edited_a_moment_ago_should_go_to_where_the_token_is_now() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let program = files.path("Shop/Shop.App/Program.cs");
    shell.open(&program);
    let id = shell.id_of("TODO: greet the customer");
    shell.edit(&program, (0, 0), "\n\n");
    shell.context.run_until_parked();

    // Act
    let outcome = shell.start("task-list.open-entry", &[("entry", &id)]);
    shell.context.run_until_parked();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.caret(), Some((program, 25)), "two characters further than in the file");
}

/// Covers TASKLIST-022 and the edge case of a document that is closed without saving: the tasks of its file on the disk are listed again.
#[test]
fn close_when_a_document_is_closed_without_saving_should_list_the_tasks_of_its_file_again() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let program = files.path("Shop/Shop.App/Program.cs");
    shell.open(&program);
    shell.edit(&program, (0, 0), "// HACK: typed just now\n");
    shell.settle();
    let with_typed = shell.descriptions().len();

    // Act
    shell.close(&program);

    // Assert
    assert_eq!(with_typed, SHOP_TASKS.len() + 1);
    assert_eq!(shell.descriptions(), SHOP_TASKS);
    assert_eq!(line_of(&shell, "TODO: greet the customer"), json!(2));
}

/// Covers TASKLIST-022: a document that is saved and closed has the tasks of its file, which are those that were typed.
#[test]
fn save_when_a_document_is_saved_and_closed_should_keep_the_tasks_that_were_typed() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let program = files.path("Shop/Shop.App/Program.cs");
    shell.open(&program);
    shell.edit(&program, (0, 0), "// HACK: typed just now\n");
    shell.settle();
    let id = shell.id_of("HACK: typed just now");

    // Act
    shell.save();
    shell.close(&program);

    // Assert
    assert_eq!(shell.descriptions().len(), SHOP_TASKS.len() + 1);
    assert_eq!((line_of(&shell, "HACK: typed just now"), shell.id_of("HACK: typed just now")), (json!(1), id), "the task stays the same one");
}
