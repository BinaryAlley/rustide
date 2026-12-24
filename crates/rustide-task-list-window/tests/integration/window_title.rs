//! Integration tests for the title of the window, which names the scope (TASKLIST-006, TASKLIST-062).

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::{
    harbor::run_as_agent,
    task_list_shell::{TaskListShell, shop},
};

/// Chooses the scope that the argument `scope` names (TASKLIST-035).
const SET_SCOPE: &str = "task-list.set-scope";

/// Every scope, by its name for commands.
const SCOPES: [&str; 5] = ["entire-solution", "current-project", "current-document", "changed-documents", "open-documents"];

/// Chooses the scope `scope` and returns the title that the state of the window gives then.
fn title_with(shell: &TaskListShell, scope: &str) -> Value {
    shell.run(SET_SCOPE, &[("scope", scope)]);
    shell.window_state("title")
}

/// Returns the value of the field `field` of the Task List in the state of the tool windows.
fn docked(shell: &TaskListShell, field: &str) -> Option<Value> {
    let docking = shell.state("shell.docking");
    let mut windows = docking.get("toolWindows").and_then(Value::as_array).into_iter().flatten();
    windows.find(|window| window.get("id") == Some(&json!("task-list"))).and_then(|window| window.get(field)).cloned()
}

/// Covers TASKLIST-006 and TASKLIST-062: the title names each scope, the current project and the current document with what they are now, and the tab keeps
/// its text.
#[test]
fn set_scope_when_each_scope_is_chosen_should_name_it_in_the_title_and_leave_the_tab() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let _window = shell.open_window();
    shell.open(&files.path("Shop/Shop.Core/Orders.cs"));

    // Act
    let titles = SCOPES.map(|scope| title_with(&shell, scope));
    let of_the_tab = (docked(&shell, "title"), docked(&shell, "tabTitle"));

    // Assert
    let expected = [
        "Task List",
        "Task List - Current Project (Shop.Core)",
        "Task List - Current Document (Orders.cs)",
        "Task List - Changed Documents",
        "Task List - Open Documents",
    ];
    assert_eq!(titles, expected.map(|title| json!(title)));
    assert_eq!(of_the_tab, (Some(json!("Task List - Open Documents")), Some(json!("Task List"))), "the title bar and the tab");
}

/// Covers TASKLIST-006: the title follows when another document becomes active, and names nothing in parentheses while there is nothing to name.
#[test]
fn title_when_another_document_becomes_active_should_name_what_is_current_now() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let loose = files.write("Shop/Apart/Loose.cs", "// HACK: nobody holds this file\n");

    // Act
    let without_a_document = [title_with(&shell, "current-document"), title_with(&shell, "current-project")];
    shell.open(&files.path("Shop/Shop.App/Cart.cs"));
    let of_the_app = shell.window_state("title");
    shell.open(&files.path("Shop/docs/Sample.cs"));
    let without_a_project = shell.window_state("title");
    shell.open(&loose);
    let of_no_solution = title_with(&shell, "current-document");
    shell.run("task-list.clear-all-filters", &[]);

    // Assert
    assert_eq!(without_a_document, [json!("Task List - Current Document"), json!("Task List - Current Project")]);
    assert_eq!(of_the_app, json!("Task List - Current Project (Shop.App)"));
    assert_eq!(without_a_project, json!("Task List - Current Project"));
    assert_eq!(of_no_solution, json!("Task List - Current Document (Loose.cs)"));
    assert_eq!(shell.window_state("title"), json!("Task List"), "every filter is cleared");
}

/// Covers TASKLIST-006, TASKLIST-061 and TASKLIST-063: an agent's command changes the title as a person's does.
#[test]
fn set_scope_when_an_agent_chooses_a_scope_should_name_it_in_the_title() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    // Act
    let outcome = run_as_agent(&shell, SET_SCOPE, &[("scope", "open-documents")]);

    // Assert
    assert_eq!((outcome, shell.window_state("title")), (CommandOutcome::Completed, json!("Task List - Open Documents")));
}
