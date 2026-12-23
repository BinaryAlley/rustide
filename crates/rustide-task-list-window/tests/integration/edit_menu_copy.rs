//! Integration tests for Copy of the Edit menu while the user works in the Task List (TASKLIST-043; MENUBAR-030), and for what it writes when an agent
//! runs it, written from the spec as the tests of the limits of agents are (TASKLIST-064, TASKLIST-065).

use gpui::ClipboardItem;
use rustide_commands::CommandOutcome;

use crate::{
    harbor::{COPY, EVERY_TASK, GIVEN_TASKS, MARK, copied, copied_descriptions, harbor, run_as_agent, seen_by_a_person, states_with_the_mark},
    task_list_shell::{SHOP_TASKS, TaskListShell, shop},
};

/// Copy of the Edit menu, which acts on what the user works in (MENUBAR-030).
const EDIT_COPY: &str = "edit.copy";

/// What the clipboard holds before the command that is tested writes to it.
const BEFORE: &str = "nothing was copied yet";

/// Covers TASKLIST-043 and MENUBAR-030: while the user works in the Task List, Copy of the Edit menu writes the selected tasks, as the list's own Copy
/// does.
#[test]
fn edit_copy_when_the_user_works_in_the_task_list_should_write_what_the_copy_of_the_list_writes() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let [second, third] = [1, 2].map(|index| SHOP_TASKS.get(index).copied().unwrap_or_default());
    shell.select(second, "only");
    shell.select(third, "toggle");
    shell.run(COPY, &[]);
    let by_the_list = copied(&shell);
    shell.context.write_to_clipboard(ClipboardItem::new_string(BEFORE.to_owned()));

    // Act
    let outcome = shell.run(EDIT_COPY, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(copied_descriptions(&shell), [second, third]);
    assert_eq!(copied(&shell), by_the_list);
}

/// Covers TASKLIST-064 and TASKLIST-065: Copy of the Edit menu is one more way to the Copy of the list, so for an agent it writes the selected tasks that
/// are given and no word of the others, though a person has selected every task.
#[test]
fn edit_copy_when_an_agent_runs_it_after_a_person_selected_every_task_should_write_only_the_tasks_given() {
    // Arrange
    let files = harbor();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();
    let seen = seen_by_a_person(&shell, &mut window);
    shell.context.write_to_clipboard(ClipboardItem::new_string(BEFORE.to_owned()));

    // Act
    let outcome = run_as_agent(&shell, EDIT_COPY, &[]);

    // Assert
    let written = copied(&shell);
    assert_eq!(seen, EVERY_TASK, "the person has selected every task");
    assert!(!written.contains(MARK), "an agent's Copy wrote a task that automation does not give: {written}");
    assert_eq!((outcome, copied_descriptions(&shell)), (CommandOutcome::Completed, GIVEN_TASKS.map(str::to_owned).to_vec()));
    assert_eq!(states_with_the_mark(&shell), Vec::<&str>::new());
}
