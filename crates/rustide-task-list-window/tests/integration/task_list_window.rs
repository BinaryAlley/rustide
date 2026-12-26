//! Integration tests for the window: its place, toolbar, columns, rows, texts and context menu, and the mouse and the keys in it (TASKLIST-001 to TASKLIST-005,
//! TASKLIST-040, TASKLIST-041, TASKLIST-044, TASKLIST-045, TASKLIST-062).

use gpui::{Modifiers, MouseButton};
use rustide_commands::{CommandId, CommandOutcome};
use rustide_task_list_window::TASK_LIST_WINDOW;
use rustide_user_interface::CommandDispatcher;
use rustide_workspace::fixtures::SolutionOnDisk;
use serde_json::{Value, json};

use crate::task_list_shell::{
    SHOP_TASKS, SHOW, TaskListShell, click, control_selector, double_click, heading_selector, press, press_on, row_selector, shop, text_in,
};

/// Returns the labels of the rows of the menu `rows`, with a dash for a separator.
fn labels(rows: &Value) -> Vec<String> {
    let label = |row: &Value| if text_in(row, "kind") == "separator" { "-".to_owned() } else { text_in(row, "label") };
    rows.as_array().into_iter().flatten().map(label).collect()
}

/// Returns the rows of the submenu `label` of the context menu of `shell`.
fn submenu(shell: &TaskListShell, label: &str) -> Value {
    let menu = shell.window_state("contextMenu");
    let row = menu.as_array().and_then(|rows| rows.iter().find(|row| text_in(row, "label") == label));
    row.and_then(|row| row.get("rows")).cloned().unwrap_or_default()
}

/// Returns the labels of the rows of `rows` that have a check mark.
fn checked(rows: &Value) -> Vec<String> {
    let rows = rows.as_array().into_iter().flatten();
    rows.filter(|row| row.get("isChecked") == Some(&json!(true))).map(|row| text_in(row, "label")).collect()
}

/// Covers TASKLIST-001: View > Task List has its label, its shortcuts and its icon, and shows the tool window.
#[test]
fn show_when_run_should_show_the_tool_window() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::new(&files).expect("the shell can be set up");
    let is_shown = || shell.context.read(|app| shell.docking.read(app).is_shown(TASK_LIST_WINDOW));
    let before = is_shown();

    // Act
    shell.run(SHOW, &[]);

    // Assert
    let command = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(SHOW)));
    let seen = command.map(|command| (command.label, command.shortcut, command.more_shortcuts.to_vec(), command.icon));
    assert_eq!(seen, Some(("Task List", Some("Ctrl+W, T"), vec!["Ctrl+\\, T"], Some("task-list"))));
    assert_eq!((before, is_shown()), (false, true));
}

/// Covers TASKLIST-002 and TASKLIST-062: the toolbar has the scope box, Clear All Filters and the search box, all of them implemented.
#[test]
fn window_state_when_nothing_is_filtered_should_list_the_toolbar() {
    // Arrange
    let files = shop();

    // Act
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    // Assert
    let toolbar = shell.window_state("toolbar");
    let controls: Vec<(String, String)> =
        toolbar.as_array().into_iter().flatten().map(|control| (text_in(control, "kind"), text_in(control, "command"))).collect();
    let expected = [("dropDownBox", "task-list.set-scope"), ("separator", ""), ("button", "task-list.clear-all-filters"), ("searchBox", "task-list.search")];
    assert_eq!(controls, expected.map(|(kind, command)| (kind.to_owned(), command.to_owned())));
    assert_eq!(text_in(&shell.control("task-list.set-scope"), "text"), "Entire Solution");
    let clear = shell.control("task-list.clear-all-filters");
    assert_eq!(
        (text_in(&clear, "tooltip"), clear.get("isEnabled"), clear.get("isChecked")),
        ("Clear All Filters".to_owned(), Some(&json!(false)), Some(&json!(false)))
    );
    assert_eq!(text_in(&shell.control("task-list.search"), "text"), "Search Task List");
    let implemented: Vec<Option<&Value>> = toolbar
        .as_array()
        .into_iter()
        .flatten()
        .filter(|control| text_in(control, "kind") != "separator")
        .map(|control| control.get("isImplemented"))
        .collect();
    assert_eq!(implemented, [Some(&json!(true)); 3]);
}

/// Covers TASKLIST-003, TASKLIST-012 and TASKLIST-062: the columns shown at first with their headings, and what a row says in each of them.
#[test]
fn window_state_when_the_window_is_drawn_should_list_the_columns_and_the_rows() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");

    // Act
    let _window = shell.open_window();

    // Assert
    let columns = shell.window_state("columns");
    let headings: Vec<(String, String)> =
        columns.as_array().into_iter().flatten().map(|column| (text_in(column, "column"), text_in(column, "heading"))).collect();
    let expected = [("priority", ""), ("description", "Description"), ("project", "Project"), ("file", "File"), ("line", "Line")];
    assert_eq!(headings, expected.map(|(column, heading)| (column.to_owned(), heading.to_owned())));
    assert_eq!(shell.row_texts(), SHOP_TASKS);
    let conflict = shell.rows().first().cloned().unwrap_or_default();
    let cells = ["kind", "priority", "description", "project", "file", "line"].map(|field| text_in(&conflict, field));
    assert_eq!(cells, ["task", "High", "UnresolvedMergeConflict in the totals", "Shop.Core", "Orders.cs", "4"]);
    assert_eq!((conflict.get("isSelected"), text_in(&conflict, "id")), (Some(&json!(false)), shell.id_of("UnresolvedMergeConflict in the totals")));
    assert_eq!(shell.cells("priority").last().map(String::as_str), Some("Normal"));
}

/// Covers TASKLIST-062 and the edge case of the hidden window: the rows are given only while the window is shown; the commands and the tasks work all the
/// same.
#[test]
fn window_state_when_the_window_is_hidden_should_give_no_rows() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let _window = shell.open_window();
    let shown = shell.rows().len();

    // Act
    shell.run("window.close-tool-window", &[("toolWindow", "task-list")]);

    // Assert
    assert_eq!((shown, shell.rows().len()), (SHOP_TASKS.len(), 0));
    assert_eq!(shell.descriptions(), SHOP_TASKS);
    shell.run("view.next-task", &[]);
    assert_eq!(shell.selected(), ["UnresolvedMergeConflict in the totals"]);
}

/// Covers TASKLIST-005: what stands in place of the tasks while there are none.
#[test]
fn window_state_when_no_task_is_shown_should_say_why() {
    // Arrange
    let mut without_tasks = SolutionOnDisk::new();
    without_tasks.write("Shop/Depot/Shelf.cs", "class Shelf { }\n");
    without_tasks.add_project("Depot", &["Shop/Depot/Shelf.cs"]);
    let files = shop();

    // Act
    let nothing_open = TaskListShell::with_nothing_open().expect("the shell can be set up");
    nothing_open.run(SHOW, &[]);
    let empty = TaskListShell::shown(&without_tasks).expect("the shell can be set up");
    let looking = TaskListShell::new(&files).expect("the shell can be set up");
    looking.start(SHOW, &[]);
    let while_looking = looking.window_state("message");
    looking.settle();
    let found = looking.window_state("message");
    looking.run("task-list.search", &[("text", "no task says this")]);

    // Assert
    assert_eq!(nothing_open.window_state("message"), Value::Null, "without a solution and a document the list is blank");
    assert_eq!(empty.window_state("message"), json!("No task comments."));
    assert_eq!(while_looking, json!("Looking for task comments..."));
    assert_eq!(found, Value::Null, "there are tasks");
    assert_eq!(looking.window_state("message"), json!("No task matches the filters."));
}

/// Covers TASKLIST-044, TASKLIST-033 and TASKLIST-038: the context menu, with a row for each column and a check mark at those shown, and the columns to
/// group by, first those that the tasks are grouped by from the outermost to the innermost. Project Rank is there and not implemented.
#[test]
fn window_state_when_read_should_list_the_context_menu_with_its_check_marks() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");

    // Act
    let menu = shell.window_state("contextMenu");
    let (columns, grouping) = (submenu(&shell, "Show Columns"), submenu(&shell, "Grouping"));
    shell.run("task-list.group-by", &[("column", "path")]);
    shell.run("task-list.group-by", &[("column", "priority")]);
    shell.run("task-list.toggle-column", &[("column", "path")]);

    // Assert
    assert_eq!(labels(&menu), ["Show Columns", "Grouping", "Lock column widths", "-", "Copy", "-", "Next Task", "Previous Task"]);
    assert_eq!(labels(&columns), ["Priority", "Description", "Project", "Project Rank", "Path", "File", "Line", "Column"]);
    assert_eq!(checked(&columns), ["Priority", "Description", "Project", "File", "Line"]);
    let rank = columns.as_array().and_then(|rows| rows.get(3)).cloned().unwrap_or_default();
    assert_eq!((rank.get("isImplemented"), text_in(&rank, "command")), (Some(&json!(false)), "task-list.show-project-rank".to_owned()));
    assert_eq!((labels(&grouping), checked(&grouping)), (["Priority", "Project", "Path", "File"].map(str::to_owned).to_vec(), Vec::new()));
    let copy = menu.as_array().and_then(|rows| rows.get(4)).cloned().unwrap_or_default();
    assert_eq!((text_in(&copy, "command"), text_in(&copy, "shortcut")), ("task-list.copy".to_owned(), "Ctrl+C".to_owned()));
    let grouped = submenu(&shell, "Grouping");
    assert_eq!(
        (labels(&grouped), checked(&grouped)),
        (["Path", "Priority", "Project", "File"].map(str::to_owned).to_vec(), vec!["Path".to_owned(), "Priority".to_owned()])
    );
    assert_eq!(checked(&submenu(&shell, "Show Columns")), ["Priority", "Description", "Project", "Path", "File", "Line"]);
    assert_eq!(shell.window_state("isContextMenuOpen"), json!(false));
}

/// Covers TASKLIST-040 and TASKLIST-041: a click selects a task, Ctrl and Shift add to the selection, and a double click or Enter goes to the task.
#[test]
fn click_when_a_row_is_clicked_should_select_it_and_a_double_click_should_go_to_the_task() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    click(&mut window, row_selector(1));
    let clicked = (shell.selected(), shell.caret());
    press_on(&mut window, row_selector(3), MouseButton::Left, Modifiers::shift(), 1);
    let with_shift = shell.selected();
    press(&mut window, "down");
    let with_key = shell.selected();
    press(&mut window, "enter");
    let with_enter = shell.caret();
    double_click(&mut window, row_selector(5));
    shell.settle();

    // Assert
    assert_eq!(clicked.0, SHOP_TASKS.get(1..2).unwrap_or_default());
    assert_eq!(clicked.1, None, "a click only selects");
    assert_eq!(with_shift, SHOP_TASKS.get(1..4).unwrap_or_default());
    assert_eq!(with_key, SHOP_TASKS.get(4..5).unwrap_or_default());
    assert_eq!(with_enter, Some((files.path("Shop/Shop.App/Program.cs"), 23)));
    assert_eq!(shell.selected(), SHOP_TASKS.get(5..6).unwrap_or_default());
    assert_eq!(shell.caret(), Some((files.path("Shop/Shop.Core/Orders.cs"), 22)));
}

/// Covers TASKLIST-045 and NAVHIST-024: going to a task from the window records the window with the task selected in it, then the document at the task's
/// line, and going back selects the task again.
#[test]
fn navigation_history_when_a_task_is_gone_to_should_hold_the_window_and_then_the_document() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();
    double_click(&mut window, row_selector(0));
    shell.settle();
    let history = shell.state("shell.navigation-history");
    shell.select("TODO: share the prices", "only");

    // Act
    let outcome = shell.run("view.navigate-backward", &[]);
    window.run_until_parked();

    // Assert
    let rows = history.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let places: Vec<[Value; 3]> = rows.iter().map(|row| ["kind", "path", "line"].map(|field| row.get(field).cloned().unwrap_or_default())).collect();
    let orders = files.path("Shop/Shop.Core/Orders.cs").to_string_lossy().into_owned();
    assert_eq!(places, [[json!("document"), json!(orders), json!(4)], [json!("toolWindow"), Value::Null, Value::Null]], "history: {history}");
    let window_row = rows.get(1).cloned().unwrap_or_default();
    assert_eq!((text_in(&window_row, "toolWindow"), text_in(&window_row, "text")), ("task-list".to_owned(), "Task List".to_owned()));
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(shell.state("shell.docking").get("active"), Some(&json!("task-list")));
    assert_eq!(shell.selected(), SHOP_TASKS.get(..1).unwrap_or_default(), "the task that was gone to is selected again");
}

/// Covers TASKLIST-045: Next Task by command records the place in the document and nothing more for the window, which showing it had recorded.
#[test]
fn navigation_history_when_the_next_task_is_gone_to_by_command_should_add_the_document_only() {
    // Arrange
    let files = shop();
    let shell = TaskListShell::shown(&files).expect("the shell can be set up");
    let kinds = || -> Vec<String> {
        let history = shell.state("shell.navigation-history");
        history.get("rows").and_then(Value::as_array).into_iter().flatten().map(|row| text_in(row, "kind")).collect()
    };
    let before = kinds();

    // Act
    let outcome = shell.run("view.next-task", &[]);
    shell.settle();

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((before, kinds()), (vec!["toolWindow".to_owned()], vec!["document".to_owned(), "toolWindow".to_owned()]));
}

/// Covers TASKLIST-031: a click on a heading sorts upwards, the next one downwards, and the third puts the order of the list back.
#[test]
fn click_when_a_heading_is_clicked_three_times_should_sort_up_down_and_not_at_all() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    let sortings: Vec<Value> = (0..3)
        .map(|_| {
            click(&mut window, heading_selector("line"));
            shell.settle();
            shell.window_state("sorting")
        })
        .collect();

    // Assert
    assert_eq!(sortings, [json!({ "column": "line", "direction": "up" }), json!({ "column": "line", "direction": "down" }), Value::Null]);
    assert_eq!(shell.row_texts(), SHOP_TASKS);
}

/// Covers TASKLIST-038 and TASKLIST-041: a double click or Enter on the row of a group collapses or expands it, and opens nothing.
#[test]
fn double_click_when_the_row_is_a_group_should_collapse_and_expand_it() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();
    shell.run("task-list.group-by", &[("column", "project")]);

    // Act
    double_click(&mut window, row_selector(0));
    shell.settle();
    let collapsed = shell.row_texts();
    press(&mut window, "enter");
    shell.settle();

    // Assert
    assert_eq!(collapsed.get(..2), Some(&["Shop.App (4)".to_owned(), "Shop.Core (2)".to_owned()][..]));
    assert_eq!(shell.row_texts().get(..2), Some(&["Shop.App (4)".to_owned(), "TODO: share the prices".to_owned()][..]));
    assert_eq!(shell.caret(), None);
}

/// Covers TASKLIST-044 and TASKLIST-062: a right click selects the task under the pointer and opens the context menu.
#[test]
fn right_click_when_a_row_is_clicked_should_select_it_and_open_the_context_menu() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    press_on(&mut window, row_selector(2), MouseButton::Right, Modifiers::none(), 1);
    shell.settle();
    window.run_until_parked();

    // Assert
    assert_eq!(shell.selected(), SHOP_TASKS.get(2..3).unwrap_or_default());
    assert_eq!(shell.window_state("isContextMenuOpen"), json!(true));
    press(&mut window, "escape");
    assert_eq!(shell.window_state("isContextMenuOpen"), json!(false));
}

/// Covers TASKLIST-036: what is typed into the search box is searched for at once, and Esc empties the box.
#[test]
fn type_when_a_text_is_typed_into_the_search_box_should_search_for_it_and_escape_should_empty_the_box() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    click(&mut window, control_selector("task-list.search"));
    window.simulate_input("cart");
    shell.settle();
    let searched = (shell.window_state("search"), shell.row_texts());
    press(&mut window, "escape");
    shell.settle();

    // Assert
    assert_eq!(
        searched,
        (json!("cart"), vec!["HACK the total is rounded here".to_owned(), "todo: empty the cart".to_owned()]),
        "the file Cart.cs and the cart"
    );
    assert_eq!((shell.window_state("search"), shell.row_texts().len()), (json!(""), SHOP_TASKS.len()));
}

/// Covers TASKLIST-035: a click on the scope box opens its list, in which no row has a check mark, and a click on a row of it chooses that scope.
#[test]
fn click_when_the_scope_box_is_clicked_should_open_the_list_of_the_scopes() {
    // Arrange
    let files = shop();
    let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
    let mut window = shell.open_window();

    // Act
    click(&mut window, control_selector("task-list.set-scope"));
    let (is_open, check_mark) = (shell.window_state("isScopeListOpen"), window.debug_bounds("icon-menu-check"));
    click(&mut window, "menu-0-row-4");
    shell.settle();

    // Assert
    assert_eq!((is_open, check_mark), (json!(true), None));
    assert_eq!((shell.window_state("scope"), shell.window_state("isScopeListOpen")), (json!("open-documents"), json!(false)));
}

/// Covers TASKLIST-044 and CTXMENU-010: Shift+F10 and the menu key open the context menu for the selected task.
#[test]
fn context_menu_when_opened_with_the_keyboard_should_be_for_the_selected_task() {
    for key in ["shift-f10", "menu"] {
        // Arrange
        let files = shop();
        let mut shell = TaskListShell::new(&files).expect("the shell can be set up");
        let mut window = shell.open_window();
        click(&mut window, row_selector(2));
        shell.settle();

        // Act
        press(&mut window, key);
        shell.settle();

        // Assert
        assert_eq!(shell.window_state("isContextMenuOpen"), json!(true), "case: {key}");
        assert_eq!(shell.selected(), SHOP_TASKS.get(2..3).unwrap_or_default(), "case: {key}");
    }
}
