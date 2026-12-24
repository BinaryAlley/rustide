//! Integration tests for the scope, the search box and Clear All Filters (TASKLIST-035 to TASKLIST-037, TASKLIST-039).

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::task_list_shell::{SHOP_TASKS, TaskListShell, shop};

/// Chooses the scope that the argument `scope` names (TASKLIST-035).
const SET_SCOPE: &str = "task-list.set-scope";

/// Shows only the tasks with the text of the argument `text` (TASKLIST-036).
const SEARCH: &str = "task-list.search";

/// Clear All Filters (TASKLIST-037).
const CLEAR: &str = "task-list.clear-all-filters";

/// The tasks of the file `Cart.cs` of the sample.
const CART_TASKS: [&str; 2] = ["HACK the total is rounded here", "todo: empty the cart"];

/// The tasks of the file `Orders.cs` of the sample.
const ORDERS_TASKS: [&str; 2] = ["UnresolvedMergeConflict in the totals", "UNDONE: cancel an order"];

/// Covers TASKLIST-035: Current Document shows the tasks of the active document, and follows when another one becomes active.
#[test]
fn set_scope_when_current_document_is_chosen_should_follow_the_active_document() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let _window = shell.open_window();
    shell.open(&files.path("Shop/Shop.App/Cart.cs"));

    // Act
    let outcome = shell.run(SET_SCOPE, &[("scope", "current-document")]);
    let of_the_cart = shell.row_texts();
    shell.open(&files.path("Shop/Shop.Core/Orders.cs"));

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(of_the_cart, CART_TASKS);
    assert_eq!(shell.row_texts(), ORDERS_TASKS);
    assert_eq!((shell.window_state("scope"), shell.control(SET_SCOPE).get("text")), (json!("current-document"), Some(&json!("Current Document"))));
    assert_eq!(shell.descriptions(), SHOP_TASKS, "the state of the tasks keeps listing every task (TASKLIST-039)");
}

/// Covers TASKLIST-035: Current Project shows the tasks of the project of the active document, and none when that belongs to no project.
#[test]
fn set_scope_when_current_project_is_chosen_should_show_the_tasks_of_the_active_documents_project() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let _window = shell.open_window();
    let loose = files.write("Shop/Apart/Loose.cs", "// HACK: nobody holds this file\n");
    shell.open(&files.path("Shop/Shop.Core/Empty.cs"));

    // Act
    shell.run(SET_SCOPE, &[("scope", "current-project")]);
    let of_the_core = shell.row_texts();
    shell.open(&files.path("Shop/Shop.App/notes.txt"));
    let of_the_app = shell.row_texts();
    shell.open(&loose);

    // Assert
    assert_eq!(of_the_core, ORDERS_TASKS);
    assert_eq!(of_the_app, SHOP_TASKS.get(1..5).unwrap_or_default(), "a file of two projects counts for the first by name");
    assert_eq!((shell.row_texts(), shell.window_state("message")), (Vec::new(), json!("No task matches the filters.")));
}

/// Covers TASKLIST-035: Open Documents shows the tasks of all open documents, and Changed Documents those of the ones with unsaved changes.
#[test]
fn set_scope_when_the_open_or_the_changed_documents_are_chosen_should_show_their_tasks() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let _window = shell.open_window();
    let orders = files.path("Shop/Shop.Core/Orders.cs");
    shell.open(&files.path("Shop/Shop.App/Cart.cs"));
    shell.open(&orders);

    // Act
    shell.run(SET_SCOPE, &[("scope", "open-documents")]);
    let of_the_open = shell.row_texts();
    shell.run(SET_SCOPE, &[("scope", "changed-documents")]);
    let of_the_changed_before = shell.row_texts();
    shell.edit(&orders, (0, 0), " ");
    shell.settle();
    let of_the_changed = shell.row_texts();
    shell.save();
    shell.settle();

    // Assert
    let [conflict, cancelled] = ORDERS_TASKS;
    assert_eq!(of_the_open, [&[conflict][..], &CART_TASKS, &[cancelled]].concat());
    assert_eq!(of_the_changed_before, Vec::<String>::new());
    assert_eq!(of_the_changed, ORDERS_TASKS);
    assert_eq!(shell.row_texts(), Vec::<String>::new(), "a saved document has no unsaved changes");
}

/// Covers TASKLIST-035 and TASKLIST-061: every scope has its name, and a name that is none is refused.
#[test]
fn set_scope_when_each_name_is_given_should_take_the_five_scopes_and_refuse_any_other() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let names = ["current-project", "current-document", "changed-documents", "open-documents", "entire-solution"];

    // Act
    let chosen: Vec<Value> = names
        .iter()
        .map(|name| {
            shell.run(SET_SCOPE, &[("scope", name)]);
            shell.window_state("scope")
        })
        .collect();
    let refused = [shell.run(SET_SCOPE, &[("scope", "everything")]), shell.run(SET_SCOPE, &[])];

    // Assert
    assert_eq!(chosen, names.map(|name| json!(name)));
    assert!(refused.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { message } if !message.is_empty())), "{refused:?}");
    assert_eq!(shell.window_state("scope"), json!("entire-solution"), "a refused command changes nothing");
}

/// Covers TASKLIST-036: the search shows the tasks that have its text in one of the columns shown, whatever its capitals, in the order they had.
#[test]
fn search_when_a_text_is_given_should_show_the_tasks_with_it_in_a_column_shown() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let _window = shell.open_window();

    // Act
    let outcome = shell.run(SEARCH, &[("text", "THE")]);
    let with_the = shell.row_texts();
    shell.run(SEARCH, &[("text", "orders.CS")]);
    let in_the_file = shell.row_texts();
    shell.run("task-list.toggle-column", &[("column", "file")]);
    let without_the_column = shell.row_texts();
    shell.run(SEARCH, &[("text", "normal")]);
    let by_priority = shell.row_texts();
    shell.run(SEARCH, &[("text", "")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(
        with_the,
        [
            "UnresolvedMergeConflict in the totals",
            "TODO: share the prices",
            "HACK the total is rounded here",
            "todo: empty the cart",
            "TODO: greet the customer",
            "TODO: write the sample"
        ]
    );
    assert_eq!(in_the_file, ORDERS_TASKS);
    assert_eq!(without_the_column, Vec::<String>::new(), "a hidden column is not searched");
    assert_eq!(by_priority, Vec::<String>::new(), "the glyph of the priority is no text");
    assert_eq!(shell.row_texts(), SHOP_TASKS, "an empty text shows all");
    assert_eq!(shell.window_state("search"), json!(""));
}

/// Covers TASKLIST-037: Clear All Filters is enabled while the scope is another one than the entire solution, and sets the scope back and empties the search
/// box. A text in the search box alone does not enable it.
#[test]
fn clear_all_filters_when_the_scope_is_narrowed_should_show_everything_again() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let _window = shell.open_window();
    shell.run(SEARCH, &[("text", "cart")]);
    let with_text_only = shell.is_enabled(CLEAR);
    shell.run(SET_SCOPE, &[("scope", "open-documents")]);
    let narrowed = (shell.is_enabled(CLEAR), shell.control(CLEAR).get("isChecked").cloned(), shell.row_texts());

    // Act
    let outcome = shell.run(CLEAR, &[]);

    // Assert
    assert!(!with_text_only);
    assert_eq!(narrowed, (true, Some(json!(true)), Vec::new()));
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((shell.window_state("scope"), shell.window_state("search")), (json!("entire-solution"), json!("")));
    assert_eq!(shell.row_texts(), SHOP_TASKS);
    assert!(!shell.is_enabled(CLEAR));
}
