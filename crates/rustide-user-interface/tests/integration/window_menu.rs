//! Integration tests for the Window menu (DOCK-037): its rows for each place where the user can work, and what a click on them does.

use rustide_commands::CommandOutcome;
use rustide_user_interface::{AUTO_HIDE, CLOSE_TOOL_WINDOW, CommandDispatcher, DOCK, DOCK_AS_TABBED_DOCUMENT, FLOAT, PIN_TAB, Setting, SettingsRegistry};
use serde_json::{Value, json};

use crate::{
    file_command_shell::{EXPLORER, FileCommandShell, OUTPUT},
    focus_after_closing::FocusShell,
    shell_outline::{SEPARATOR, menu_at},
};

/// The menu, for [`menu_at`].
const WINDOW: &[&str] = &["Window"];

/// The rows about saved layouts and about all windows, which are the same wherever the user works, with the separators around them.
const ROWS_OF_ALL_PLACES: [&str; 12] = [
    SEPARATOR,
    "Save Window Layout (red)",
    "Apply Window Layout > (red)",
    "Manage Window Layouts (red)",
    "Reset Window Layout",
    SEPARATOR,
    "[x] Show Sidebar Tabs (red)",
    "Auto Hide All (red)",
    "Close All Tabs",
    "Close Document Tabs",
    "Restore Closed Tab (gray)",
    SEPARATOR,
];

/// Those of them that are gray while no document is open.
const ROWS_ABOUT_TABS: [&str; 2] = ["Close All Tabs", "Close Document Tabs"];

/// The last row, below the documents.
const LAST_ROW: &str = "Windows... (red)";

/// Returns the rows of the Window menu as a person sees them: a check mark, the label, and whether the row is gray or red.
fn rows(shell: &FileCommandShell) -> Vec<String> {
    let rows = menu_at(shell, WINDOW).get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    rows.iter().map(row_text).collect()
}

/// Returns `row`, a row of a menu in a state, as a person sees it.
pub(crate) fn row_text(row: &Value) -> String {
    let is = |field: &str| row.get(field).and_then(Value::as_bool);
    if row.get("kind") == Some(&json!("separator")) {
        return SEPARATOR.to_owned();
    }
    let label = row.get("label").and_then(Value::as_str).unwrap_or_default();
    let mark = if is("isChecked") == Some(true) { "[x] " } else { "" };
    let arrow = if row.get("kind") == Some(&json!("submenu")) { " >" } else { "" };
    let state = match (is("isImplemented"), is("isEnabled")) {
        (Some(false), _) => " (red)",
        (_, Some(false)) => " (gray)",
        _ => "",
    };
    format!("{mark}{label}{arrow}{state}")
}

/// Returns the whole menu with `first` above the [`ROWS_OF_ALL_PLACES`] and `documents` below them.
fn expected(first: &[&str], documents: &[&str]) -> Vec<String> {
    let gray: &[&str] = if documents.is_empty() { &ROWS_ABOUT_TABS } else { &[] };
    let rows = [first, &ROWS_OF_ALL_PLACES, documents, &[LAST_ROW]].concat();
    rows.into_iter().map(|row| if gray.contains(&row) { format!("{row} (gray)") } else { row.to_owned() }).collect()
}

/// Returns the labels of the rows that name a document.
fn numbered(shell: &FileCommandShell) -> Vec<String> {
    rows(shell).into_iter().filter(|row| row.trim_start_matches("[x] ").starts_with(|first: char| first.is_ascii_digit())).collect()
}

/// Covers DOCK-037: the rows and their order while no document is open and the user works in no tool window, in a document, and in a docked and a floating tool
/// window.
#[test]
fn window_menu_when_the_user_works_somewhere_should_have_the_rows_for_that_place() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");

    // Act
    let nowhere = rows(&shell);
    shell.open("first.txt");
    let in_a_document = rows(&shell);
    shell.run("window.float-document", &[]);
    let in_a_floating_document = rows(&shell);
    shell.run("window.dock-document", &[]);
    shell.show(EXPLORER);
    let in_a_docked_window = rows(&shell);
    shell.run(FLOAT.as_str(), &[("toolWindow", EXPLORER.as_str())]);
    shell.show(EXPLORER);
    let in_a_floating_window = rows(&shell);

    // Assert
    let documents = ["[x] 1 first.txt"];
    assert_eq!(nowhere, expected(&["Float (gray)", "Dock (gray)", "Auto Hide (gray)", "Close (gray)", SEPARATOR, "Pin Tab (gray)"], &[]));
    assert_eq!(in_a_document, expected(&["Float", "Dock (gray)", "Auto Hide (gray)", SEPARATOR, "Pin Tab", "Set Tab Color > (red)"], &documents));
    let floating_document = ["Float", "Dock", "Auto Hide (gray)", SEPARATOR, "Pin Tab", "Set Tab Color > (red)"];
    assert_eq!(in_a_floating_document, expected(&floating_document, &documents));
    let docked = ["Float", "Dock (gray)", "Dock as Tabbed Document (red)", "Auto Hide", "Close", SEPARATOR, "Pin Tab (gray)"];
    assert_eq!(in_a_docked_window, expected(&docked, &documents));
    let floating = ["Float (gray)", "Dock", "Dock as Tabbed Document (red)", "Auto Hide (gray)", "Close", SEPARATOR, "Pin Tab (gray)"];
    assert_eq!(in_a_floating_window, expected(&floating, &documents));
}

/// Covers DOCK-037: the documents have their numbers in the order of the tabs, the active one has the check mark, and one with unsaved changes its "*".
#[test]
fn window_menu_when_documents_are_open_should_number_them_and_mark_the_active_one() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let first = shell.open("first.txt");
    shell.open("second.txt");

    // Act
    let second_is_active = numbered(&shell);
    shell.change(&first);
    shell.run("window.activate-document", &[("path", &first.to_string_lossy())]);

    // Assert
    assert_eq!(second_is_active, ["[x] 1 second.txt", "2 first.txt"]);
    assert_eq!(numbered(&shell), ["1 second.txt", "[x] 2 first.txt*"]);
}

/// Covers DOCK-037 and OPTENV-026: the setting says how many documents are listed at most, and a value outside its limits counts as none.
#[test]
fn window_menu_when_the_setting_changes_should_list_that_many_documents() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    for number in 1..=12 {
        shell.open(&format!("document{number}.txt"));
    }
    let setting = Setting { name: "environment.window-menu-item-count", default: Value::Null, description: "" };
    let by_default = numbered(&shell).len();

    for (value, count) in [(json!(3), 3), (json!(1), 1), (json!(24), 12), (json!(0), 10), (json!(25), 10)] {
        // Act
        shell.context.update(|app| SettingsRegistry::set(app, &setting, value.clone()));

        // Assert
        assert_eq!(numbered(&shell).len(), count, "{value}");
    }
    assert_eq!(by_default, 10);
}

/// Covers DOCK-037: the menu that a person opens has the rows of the moment, and a row acts on the tool window that the user worked in, which the menu has
/// taken the focus from, and on the document that it names.
#[test]
fn simulate_click_when_a_row_is_clicked_should_act_on_the_window_in_use_and_the_document_named() {
    // Arrange
    let mut focus_shell = FocusShell::new().expect("the shell can be set up");
    focus_shell.shell.show(OUTPUT);
    focus_shell.shell.open("first.txt");
    focus_shell.shell.open("second.txt");
    focus_shell.shell.show(EXPLORER);

    // Act
    focus_shell.click("menu-strip-Window");
    focus_shell.click("menu-0-row-0");
    let floating = [EXPLORER, OUTPUT].map(|id| focus_shell.window.read(|app| focus_shell.shell.docking.read(app).layout().is_floating(id)));
    focus_shell.click("menu-strip-Window");
    let first_document = rows(&focus_shell.shell).iter().position(|row| row == "2 first.txt").expect("the document has a row");
    focus_shell.click(format!("menu-0-row-{first_document}").leak());

    // Assert
    assert_eq!(floating, [true, false], "Float acts on the window in use");
    let (_, active) = focus_shell.shell.tabs();
    assert!(active.is_some_and(|path| path.ends_with("first.txt")), "the row activates its document");
}

/// Covers DOCK-037 and DOCK-021: of the rows that move a tool window only Close has an icon, and Pin Tab has one.
#[test]
fn command_when_it_has_a_row_in_the_window_menu_should_have_an_icon_only_where_the_menu_shows_one() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");

    // Act
    let icons = [FLOAT, DOCK, DOCK_AS_TABBED_DOCUMENT, AUTO_HIDE, CLOSE_TOOL_WINDOW, PIN_TAB]
        .map(|id| shell.context.read(|app| CommandDispatcher::command(app, id)).and_then(|command| command.icon));

    // Assert
    assert_eq!(icons, [None, None, None, None, Some("close"), Some("pin")]);
}

/// Covers DOCK-037 and AGENTS.md rule 30: a row that does nothing yet says so when it is run.
#[test]
fn run_when_a_row_of_the_window_menu_is_not_built_should_say_so() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let ids = ["window.save-window-layout", "window.manage-window-layouts", "window.show-sidebar-tabs", "window.auto-hide-all", "window.windows"];

    for id in ids {
        // Act
        let outcome = shell.run(id, &[]);

        // Assert
        assert!(matches!(outcome, CommandOutcome::NotImplemented { .. }), "{id}: {outcome:?}");
    }
}
