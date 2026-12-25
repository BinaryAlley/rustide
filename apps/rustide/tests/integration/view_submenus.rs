//! Integration tests for the submenus Other Windows, Toolbars and Find Results of the View menu (MENUBAR-053 to MENUBAR-055), and for the menu that a right
//! click on the toolbar row opens. The row Debug of Toolbars during a session is tested in the crate that has the sessions.

use gpui::{Modifiers, MouseButton, point, px};
use rustide_commands::{CommandId, CommandOutcome};
use rustide_user_interface::CommandDispatcher;
use serde_json::{Value, json};

use crate::edit_shell::EditShell;

/// Shows and hides the toolbar Standard.
const STANDARD: &str = "view.toolbar-standard";

/// Shows and hides the toolbar Debug.
const DEBUG: &str = "view.toolbar-debug";

/// The debug selector of a button of the toolbar Standard.
const SAVE_ALL_BUTTON: &str = "file.save-all-button";

/// Returns the rows of the submenu `label` of the View menu, or `None` when the menu has no such row.
fn submenu(shell: &EditShell, label: &str) -> Option<Vec<Value>> {
    let rows = shell.menu("View");
    rows.iter().find(|row| row["label"] == label)?.get("rows")?.as_array().cloned()
}

/// Returns what `row` shows: its command, label and shortcut, whether it is implemented, and whether it has a check mark. A separator has none of them.
fn shown(row: &Value) -> Value {
    json!([row["command"], row["label"], row["shortcut"], row["isImplemented"], row["isChecked"] == true])
}

/// Returns whether the row Standard has a check mark.
fn is_standard_checked(shell: &EditShell) -> bool {
    submenu(shell, "Toolbars").unwrap_or_default().iter().any(|row| row["command"] == STANDARD && row["isChecked"] == true)
}

/// Returns the windows with results, in the order of their numbers.
fn results_windows(shell: &EditShell) -> Vec<Value> {
    shell.state("find-in-files.results-windows").get("windows").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Covers MENUBAR-053, MENUBAR-054, MENUBAR-050 and NOTDONE-001: the rows in their order, those that do nothing yet in red, and a check mark for the toolbar
/// that is shown. The rows of toolbars have no icons.
#[test]
fn menus_state_when_read_should_list_the_rows_of_other_windows_and_toolbars() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    let none = Value::Null;

    // Act
    let [other_windows, toolbars] =
        ["Other Windows", "Toolbars"].map(|label| submenu(&shell, label).unwrap_or_default().iter().map(shown).collect::<Vec<Value>>());

    // Assert
    assert_eq!(
        other_windows,
        [json!(["view.containers", "Containers", "Ctrl+K, Ctrl+O", true, false]), json!(["view.code-coverage", "Code Coverage", none, false, false]),]
    );
    assert_eq!(
        toolbars,
        [
            json!([DEBUG, "Debug", none, true, false]),
            json!([STANDARD, "Standard", none, true, true]),
            json!(["view.toolbar-text-editor", "Text Editor", none, false, false]),
            json!([none, none, none, none, false]),
            json!(["tools.customize", "Customize...", none, false, false]),
        ]
    );
    let icons = [DEBUG, STANDARD, "view.toolbar-text-editor"]
        .map(|id| shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id))).and_then(|command| command.icon));
    assert_eq!(icons, [None; 3]);
}

/// Covers MENUBAR-054: choosing Standard hides the toolbar, in the window and in the state, and choosing it again brings it back as it was.
#[test]
fn run_when_the_toolbar_standard_is_chosen_should_hide_it_and_show_it_again() {
    // Arrange
    let mut shell = EditShell::new().expect("the workbench opens");
    let mut seen = Vec::new();

    // Act
    for _ in 0..3 {
        let is_drawn = shell.window.debug_bounds(SAVE_ALL_BUTTON).is_some();
        seen.push((is_standard_checked(&shell), is_drawn, shell.state("shell.toolbar")));
        shell.run(STANDARD, &[]);
        shell.window.run_until_parked();
    }

    // Assert
    let [at_first, hidden, again] = seen.as_slice() else { panic!("three readings were made: {seen:?}") };
    assert_eq!((at_first.0, at_first.1), (true, true));
    assert_eq!(*hidden, (false, false, json!([])));
    assert_eq!(again, at_first);
}

/// Covers MENUBAR-054: a right click on the toolbar row opens the menu of the toolbars, with the same rows, and its rows work.
#[test]
fn simulate_mouse_down_when_the_right_button_is_pressed_on_the_toolbar_row_should_open_the_menu_of_the_toolbars() {
    // Arrange
    let mut shell = EditShell::new().expect("the workbench opens");
    let button = shell.window.debug_bounds(SAVE_ALL_BUTTON).expect("the toolbar is drawn");
    let left_of_the_buttons = point(px(4.0), button.center().y);

    // Act
    shell.window.simulate_mouse_down(left_of_the_buttons, MouseButton::Right, Modifiers::none());
    shell.window.simulate_mouse_up(left_of_the_buttons, MouseButton::Right, Modifiers::none());
    shell.window.run_until_parked();
    let drawn = ["menu-0-row-0", "menu-0-row-4", "menu-0-row-5"].map(|selector| shell.window.debug_bounds(selector).is_some());
    let was_checked = is_standard_checked(&shell);
    shell.click("menu-0-row-1");

    // Assert
    assert_eq!(drawn, [true, true, false], "the menu has the five rows of the submenu");
    assert_eq!((was_checked, is_standard_checked(&shell)), (true, false), "the second row is Standard");
}

/// Covers MENUBAR-055 and MENUBAR-024: Find Results comes with the first results, has a row for each window with results, which shows that window, and goes
/// with the last of them.
#[test]
fn menus_state_when_windows_with_results_open_and_close_should_list_them_under_find_results() {
    // Arrange
    let mut shell = EditShell::new().expect("the workbench opens");
    shell.open("Notes.txt", "cart one\ncart two\n").expect("the file opens");
    let before = submenu(&shell, "Find Results");
    for text in ["cart", "two"] {
        shell.run("find-in-files.find-all", &[("text", text), ("lookIn", "current-document")]);
        shell.settle();
        shell.run("find-in-files.keep-results", &[]);
    }
    let windows = results_windows(&shell);
    let position = shell.menu("View").iter().position(|row| row["label"] == "Find Results").unwrap_or_default();

    // Act
    let rows = submenu(&shell, "Find Results").unwrap_or_default();
    let was_opened = shell.click("menu-strip-View") && shell.click(Box::leak(format!("menu-0-row-{position}").into_boxed_str()));
    let was_chosen = shell.click("menu-1-row-0");
    let used_last: Vec<bool> = results_windows(&shell).iter().map(|window| window["isUsedLast"] == true).collect();
    for window in &windows {
        shell.run("window.close-tool-window", &[("toolWindow", window["toolWindow"].as_str().unwrap_or_default())]);
    }

    // Assert
    assert_eq!((before, windows.len()), (None, 2));
    let expected: Vec<Value> = windows.iter().map(|window| json!(["find-in-files.show-results", window["title"], null, true, false])).collect();
    assert_eq!(rows.iter().map(shown).collect::<Vec<Value>>(), expected);
    assert!(was_opened && was_chosen, "the rows are drawn");
    assert_eq!(used_last, [true, false], "the first row shows the first window");
    assert_eq!(submenu(&shell, "Find Results"), None, "every window with results is closed");
}

/// Covers MENUBAR-054: without a debug session there is no toolbar Debug to show, so its row is disabled and the command says why.
#[test]
fn run_when_the_toolbar_debug_is_chosen_without_a_session_should_fail_with_the_reason() {
    // Arrange
    let shell = EditShell::new().expect("the workbench opens");
    let toolbar = shell.state("shell.toolbar");
    let rows = submenu(&shell, "Toolbars").unwrap_or_default();

    // Act
    let outcome = shell.run(DEBUG, &[]);

    // Assert
    assert_eq!(rows.iter().find(|row| row["command"] == DEBUG).map(|row| row["isEnabled"].clone()), Some(json!(false)));
    assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "{outcome:?}");
    assert_eq!(shell.state("shell.toolbar"), toolbar);
}
