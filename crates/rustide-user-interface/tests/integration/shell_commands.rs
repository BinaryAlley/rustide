//! Integration tests for the main toolbar's file commands and the File menu's rows for them, read and run as automation
//! does (specs/shell/file-commands.md).

use rustide_commands::{CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, SelectedItems};
use serde_json::{Value, json};

use crate::file_command_shell::{EXPLORER, FileCommandShell, UNTOUCHED, entry_of, one};

/// New Project, which is not implemented yet (FILECMD-010).
const NEW_PROJECT: &str = "file.new-project";

/// Opens the New Project list, or closes it when it is open: the button's drop-down part (FILECMD-011).
const NEW_PROJECT_LIST: &str = "file.new-project-list";

/// Closes the New Project list without running anything: Esc or a click outside it.
const CLOSE_NEW_PROJECT_LIST: &str = "file.close-new-project-list";

/// Open File.
const OPEN_FILE: &str = "file.open-file";

/// Save Selected Items.
const SAVE: &str = "file.save";

/// Save All.
const SAVE_ALL: &str = "file.save-all";

/// Returns whether the New Project list is open, as the toolbar's state says.
fn is_new_project_list_open(shell: &FileCommandShell) -> Option<bool> {
    shell.toolbar_button(NEW_PROJECT).pointer("/dropDown/isOpen").and_then(Value::as_bool)
}

/// Covers FILECMD-001, FILECMD-002, FILECMD-004, FILECMD-010, FILECMD-012, FILECMD-015, FILECMD-031, FILECMD-041, MAINWIN-044 and
/// NOTDONE-006: the second group follows the navigation buttons, between two separators.
#[test]
fn toolbar_state_when_nothing_is_open_should_list_the_four_file_buttons_after_the_navigation_group() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");

    // Act
    let toolbar = shell.state("shell.toolbar");

    // Assert
    let entries = toolbar.as_array().cloned().unwrap_or_default();
    let kinds: Vec<Option<&str>> = entries.iter().map(|entry| entry.get("kind").and_then(Value::as_str)).collect();
    let separator = Some("separator");
    let button = Some("button");
    assert_eq!(kinds.get(2..8), Some([separator, button, button, button, button, separator].as_slice()), "toolbar: {toolbar}");
    let fields: Vec<Value> = entries
        .iter()
        .skip(3)
        .take(4)
        .map(|entry| {
            json!({
                "command": entry.get("command"),
                "tooltip": entry.get("tooltip"),
                "isImplemented": entry.get("isImplemented"),
                "isEnabled": entry.get("isEnabled"),
            })
        })
        .collect();
    assert_eq!(
        fields,
        [
            json!({ "command": NEW_PROJECT, "tooltip": "New Project (Ctrl+Shift+N)", "isImplemented": false, "isEnabled": true }),
            json!({ "command": OPEN_FILE, "tooltip": "Open File (Ctrl+O)", "isImplemented": true, "isEnabled": true }),
            json!({ "command": SAVE, "tooltip": "Save Selected Items (Ctrl+S)", "isImplemented": true, "isEnabled": false }),
            json!({ "command": SAVE_ALL, "tooltip": "Save All (Ctrl+Shift+S)", "isImplemented": true, "isEnabled": true }),
        ],
        "toolbar: {toolbar}"
    );
    let has_list: Vec<bool> = entries.iter().skip(3).take(4).map(|entry| entry.get("dropDown").is_some_and(Value::is_object)).collect();
    assert_eq!(has_list, [true, false, false, false], "FILECMD-002: only New Project has a drop-down part");
}

/// Covers FILECMD-005, FILECMD-012, FILECMD-015 and FILECMD-041: each button is enabled exactly when its File menu row is,
/// and the tooltips of all but Save Selected Items never change (FILECMD-004).
#[test]
fn toolbar_state_when_what_is_open_changes_should_enable_each_button_with_its_file_menu_row() {
    // Arrange
    let mut shell = FileCommandShell::new().expect("the shell can be set up");
    let cases = [("nothing open", [true, true, false, true]), ("a solution open", [true, true, false, true]), ("a document open", [true; 4])];
    let tooltips = |current: &FileCommandShell| [NEW_PROJECT, OPEN_FILE, SAVE_ALL].map(|command| current.toolbar_button(command).get("tooltip").cloned());
    let tooltips_at_first = tooltips(&shell);

    for (case, expected) in cases {
        match case {
            "a solution open" => shell.open_solution().expect("the solution file can be written"),
            "a document open" => {
                shell.open("toolbar-document.txt");
            }
            _ => {}
        }

        // Act
        let buttons = [NEW_PROJECT, OPEN_FILE, SAVE, SAVE_ALL].map(|command| shell.toolbar_button(command).get("isEnabled").and_then(Value::as_bool));

        // Assert
        assert_eq!(buttons, expected.map(Some), "case: {case}");
        let file_menu = shell.file_menu();
        let submenu_row = |label: &str, command: &str| {
            let submenu = file_menu.as_array().and_then(|rows| rows.iter().find(|row| row.get("label") == Some(&json!(label)))).cloned().unwrap_or_default();
            entry_of(submenu.get("rows").unwrap_or(&Value::Null), command).get("isEnabled").and_then(Value::as_bool)
        };
        let rows = [submenu_row("New", NEW_PROJECT), submenu_row("Open", OPEN_FILE), shell.file_menu_row(SAVE).1, shell.file_menu_row(SAVE_ALL).1];
        assert_eq!(rows, buttons, "case: {case}: menu: {file_menu}");
        assert_eq!(tooltips(&shell), tooltips_at_first, "case: {case}");
    }
}

/// Covers FILECMD-011 and FILECMD-041: the New Project list holds one row, which runs the button's own command.
#[test]
fn toolbar_state_when_read_should_list_the_one_row_of_the_new_project_list() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");

    // Act
    let button = shell.toolbar_button(NEW_PROJECT);

    // Assert
    assert_eq!(button.pointer("/dropDown/command"), Some(&json!(NEW_PROJECT_LIST)), "button: {button}");
    assert_eq!(button.pointer("/dropDown/isOpen"), Some(&json!(false)), "button: {button}");
    let rows = button.pointer("/dropDown/rows").and_then(Value::as_array).cloned().unwrap_or_default();
    assert_eq!(rows.len(), 1, "button: {button}");
    let row = rows.first().cloned().unwrap_or_default();
    assert_eq!(row.get("kind"), Some(&json!("command")), "row: {row}");
    assert_eq!(row.get("command"), Some(&json!(NEW_PROJECT)), "row: {row}");
    assert_eq!(row.get("label"), Some(&json!("New Project...")), "row: {row}");
    assert_eq!(row.get("shortcut"), Some(&json!("Ctrl+Shift+N")), "row: {row}");
    assert_eq!(row.get("isEnabled"), Some(&json!(true)), "row: {row}");
    assert_eq!(row.get("isImplemented"), Some(&json!(false)), "row: {row}");
}

/// Covers FILECMD-011 and FILECMD-040: the list opens and closes by command, although New Project itself is not
/// implemented yet.
#[test]
fn new_project_list_when_run_should_open_the_list_and_close_it_when_run_again_or_closed() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");

    // Act
    let opened = shell.run(NEW_PROJECT_LIST, &[]);
    let is_open = is_new_project_list_open(&shell);
    shell.run(NEW_PROJECT_LIST, &[]);
    let is_open_after_toggle = is_new_project_list_open(&shell);
    shell.run(NEW_PROJECT_LIST, &[]);
    let closed = shell.run(CLOSE_NEW_PROJECT_LIST, &[]);

    // Assert
    assert_eq!(opened, CommandOutcome::Completed);
    assert_eq!(is_open, Some(true));
    assert_eq!(is_open_after_toggle, Some(false));
    assert_eq!(closed, CommandOutcome::Completed);
    assert_eq!(is_new_project_list_open(&shell), Some(false));
}

/// Covers FILECMD-010: until its dialog has a spec, New Project reports that it is not implemented.
#[test]
fn new_project_when_run_should_say_that_it_is_not_implemented() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    shell.set_status(UNTOUCHED);

    // Act
    let outcome = shell.run(NEW_PROJECT, &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::NotImplemented { .. }), "unexpected outcome: {outcome:?}");
    assert!(shell.status().contains("New Project"), "the status bar says so: {}", shell.status());
}

/// Covers FILECMD-005 and FILECMD-011: New Project is in File > New, with its shortcut, marked as not implemented.
#[test]
fn menus_state_when_read_should_hold_new_project_under_file_new() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");

    // Act
    let file_menu = shell.file_menu();

    // Assert
    let new_menu = file_menu.as_array().and_then(|rows| rows.iter().find(|row| row.get("label") == Some(&json!("New")))).cloned().unwrap_or_default();
    let row = entry_of(new_menu.get("rows").unwrap_or(&Value::Null), NEW_PROJECT);
    assert_eq!(row.get("shortcut"), Some(&json!("Ctrl+Shift+N")), "menu: {new_menu}");
    assert_eq!(row.get("isEnabled"), Some(&json!(true)), "menu: {new_menu}");
    assert_eq!(row.get("isImplemented"), Some(&json!(false)), "menu: {new_menu}");
    assert_eq!(new_menu.get("isImplemented"), Some(&json!(false)), "NOTDONE-002: nothing in the submenu works yet: {new_menu}");
}

/// Covers FILECMD-004, FILECMD-023, FILECMD-025, FILECMD-041 and MENUBAR-021: the row and the button's tooltip name what Save
/// Selected Items applies to, changed or not, and the row is enabled with the command.
#[test]
fn menus_state_when_what_save_applies_to_changes_should_name_it_in_the_save_row_and_the_tooltip() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let save_row = |current: &FileCommandShell| {
        let (label, is_enabled) = current.file_menu_row(SAVE);
        let tooltip = current.toolbar_button(SAVE).get("tooltip").and_then(Value::as_str).map(str::to_owned);
        (label.unwrap_or_default(), tooltip.unwrap_or_default(), is_enabled)
    };

    // Act
    let no_document = save_row(&shell);
    let selected = shell.open("label-selected.txt");
    let active = shell.open("label-active.txt");
    let unchanged_document = save_row(&shell);
    shell.change(&active);
    let changed_document = save_row(&shell);
    shell.change(&selected);
    shell.select(&one("label-selected.txt"), &[&selected]);
    shell.show(EXPLORER);
    let one_item = save_row(&shell);
    shell.select(&SelectedItems::Several, &[&selected, &active]);
    let several_items = save_row(&shell);
    shell.select(&SelectedItems::Nothing, &[]);
    let no_item = save_row(&shell);
    shell.run("window.activate-document", &[("path", &active.to_string_lossy())]);
    let document_again = save_row(&shell);

    // Assert
    let row = |label: &str, is_enabled: bool| (label.to_owned(), format!("{label} (Ctrl+S)"), Some(is_enabled));
    assert_eq!(no_document, row("Save Selected Items", false));
    assert_eq!(unchanged_document, row("Save label-active.txt", true));
    assert_eq!(changed_document, row("Save label-active.txt", true), "the name comes without the unsaved-changes marker");
    assert_eq!(one_item, row("Save label-selected.txt", true));
    assert_eq!(several_items, row("Save Selected Items", true));
    assert_eq!(no_item, row("Save Selected Items", false));
    assert_eq!(document_again, row("Save label-active.txt", true));
    assert_eq!(shell.file_menu_row(SAVE_ALL).0.as_deref(), Some("Save All"), "Save All names nothing");
}

/// Covers FILECMD-005 and FILECMD-010: the shortcuts are global, so they work wherever the focus is, and only New Project
/// is not implemented.
#[test]
fn register_shell_commands_when_called_should_register_the_file_commands_with_their_global_shortcuts() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");
    let cases = [
        (NEW_PROJECT, Some("Ctrl+Shift+N"), false),
        (NEW_PROJECT_LIST, None, true),
        (CLOSE_NEW_PROJECT_LIST, None, true),
        (OPEN_FILE, Some("Ctrl+O"), true),
        (SAVE, Some("Ctrl+S"), true),
        (SAVE_ALL, Some("Ctrl+Shift+S"), true),
    ];

    for (id, shortcut, is_implemented) in cases {
        // Act
        let command = shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id)));

        // Assert
        let command = command.expect("the command is registered");
        assert_eq!(command.shortcut, shortcut, "case: {id}");
        assert_eq!(command.shortcut_context, None, "case: {id}");
        assert_eq!(shell.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(id))), is_implemented, "case: {id}");
    }
}

/// Covers FILECMD-011 and the icon column of MENUBAR-020: the New Project row and both save rows show glyphs, and Save
/// All's is not Save's.
#[test]
fn register_shell_commands_when_called_should_give_new_project_and_the_save_commands_their_own_icons() {
    // Arrange
    let shell = FileCommandShell::new().expect("the shell can be set up");

    // Act
    let icons =
        [NEW_PROJECT, SAVE, SAVE_ALL].map(|id| shell.context.read(|app| CommandDispatcher::command(app, CommandId::new(id)).and_then(|command| command.icon)));

    // Assert
    assert!(icons.iter().all(Option::is_some), "icons: {icons:?}");
    assert!(icons[0] != icons[1] && icons[1] != icons[2] && icons[0] != icons[2], "icons: {icons:?}");
}
