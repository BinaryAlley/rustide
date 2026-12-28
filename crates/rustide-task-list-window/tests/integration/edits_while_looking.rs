//! Integration tests for edits of an open document that the list has no answer for yet, and for edits that are taken back (TASKLIST-021; AGENTS.md
//! rule 25).

use std::fs;

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::task_list_shell::{SHOP_TASKS, SHOW, TaskListShell, shop, text_in};

/// Takes the last edit of the active document back.
const UNDO: &str = "edit.undo";

/// The task of the file `Program.cs` of the sample, which stands in its second line.
const GREET: &str = "TODO: greet the customer";

/// Returns the line of the task of `shell` that says `description`, or null when no task says so.
fn line_of(shell: &TaskListShell, description: &str) -> Value {
    let task = shell.tasks().into_iter().find(|task| text_in(task, "description") == description);
    task.and_then(|task| task.get("line").cloned()).unwrap_or_default()
}

/// Covers TASKLIST-021 and AGENTS.md rule 25: the answer of a look for a text that was edited since is moved with the edits, or dropped. This test fails:
/// the list takes no note of an edit of a document while its first look still runs, so that look's answer for the text before the edit puts the task on its
/// old line, until the document is looked through again a moment after the last key.
#[test]
fn edit_when_it_is_made_while_the_first_look_runs_should_not_leave_the_tasks_on_the_lines_of_the_text_before_it() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::new(&files).expect("the shell can be set up");
    let program = files.path("Shop/Shop.App/Program.cs");
    shell.open(&program);

    // Act
    shell.start(SHOW, &[]);
    shell.edit(&program, (0, 0), "\n\n");
    shell.context.run_until_parked();
    let after_the_first_look = (line_of(&shell, GREET), shell.descriptions().len());
    shell.settle();

    // Assert
    let (line, listed) = after_the_first_look;
    assert!(listed >= SHOP_TASKS.len() - 1, "the first look has come to its end: {listed} tasks are listed");
    assert!(
        [json!(4), Value::Null].contains(&line),
        "the task stands in line 4 of the text as it is now, but the list says {line}: the answer for the text before the edit was neither moved nor dropped"
    );
    assert_eq!(line_of(&shell, GREET), json!(4), "once the document was looked through again");
}

/// Covers TASKLIST-021: an edit that is taken back counts as any other edit, so a task that was typed and undone is off the list again.
#[test]
fn undo_when_a_typed_task_is_taken_back_should_take_it_off_the_list_again() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let program = files.path("Shop/Shop.App/Program.cs");
    shell.open(&program);
    shell.edit(&program, (0, 0), "// HACK: typed just now\n");
    shell.settle();
    let with_the_typed_task = shell.descriptions().len();

    // Act
    let undone = shell.run(UNDO, &[]);

    // Assert
    assert_eq!(undone, CommandOutcome::Completed);
    assert_eq!(with_the_typed_task, SHOP_TASKS.len() + 1);
    assert_eq!(shell.descriptions(), SHOP_TASKS);
    assert_eq!(line_of(&shell, GREET), json!(2));
}

/// Covers TASKLIST-021 and AGENTS.md rule 25: taking an edit back moves the tasks back at once, before the document is looked through again, and a task
/// keeps its id through both.
#[test]
fn undo_when_lines_typed_above_a_task_are_taken_back_should_move_the_task_back_at_once() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let program = files.path("Shop/Shop.App/Program.cs");
    shell.open(&program);
    let id = shell.id_of(GREET);
    shell.edit(&program, (0, 0), "\n\n");
    shell.context.run_until_parked();
    let moved = line_of(&shell, GREET);

    // Act
    let undone = shell.start(UNDO, &[]);
    shell.context.run_until_parked();
    let at_once = (line_of(&shell, GREET), shell.id_of(GREET));
    shell.settle();

    // Assert
    assert_eq!((moved, undone), (json!(4), CommandOutcome::Completed));
    assert_eq!(at_once, (json!(2), id.clone()), "before the document is looked through again");
    assert_eq!((line_of(&shell, GREET), shell.id_of(GREET)), (json!(2), id));
}

/// Covers TASKLIST-021 as ERRORLIST-033 has it: a task between two carets that type stays at its line at once, and is there again when that is undone.
#[test]
fn insert_text_when_carets_are_above_and_below_a_task_should_move_the_task_with_its_line_at_once() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let program = files.path("Shop/Shop.App/Program.cs");
    shell.open(&program);
    let text = fs::read_to_string(&program).expect("the file can be read");
    let last_line = text.rfind('}').unwrap_or_default().to_string();
    shell.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    shell.run("edit.insert-caret", &[("anchor", &last_line)]);

    // Act
    shell.start("editor.insert-text", &[("text", "\n")]);
    shell.context.run_until_parked();
    let at_once = line_of(&shell, GREET);
    shell.start(UNDO, &[]);
    shell.context.run_until_parked();

    // Assert
    assert_eq!(at_once, json!(3), "before the document is looked through again");
    assert_eq!(line_of(&shell, GREET), json!(2), "once that is undone");
}
