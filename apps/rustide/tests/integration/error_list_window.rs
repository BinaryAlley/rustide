//! Integration tests for the Error List's window in the [`rustide::Workbench`]: its row in the View menu, and the keys and clicks that mean another thing in
//! the editor beside it (specs/build/error-list.md, specs/build/shared-behavior.md).

use std::time::Duration;

use gpui::{Modifiers, MouseButton, MouseDownEvent, MouseUpEvent};
use rustide_commands::CommandOutcome;
use rustide_user_interface::ErrorListService;
use rustide_workspace::{EntryPlace, ErrorListEntry, Severity, SourcePosition};
use serde_json::{Value, json};

use crate::{
    edit_menu::{FOCUSED_COMMANDS, is_enabled},
    edit_shell::{EditShell, Place},
};

/// Returns the shell with the document `Notes.txt` open and, in the Error List, the errors `one` and `two` at its lines 1 and 2.
fn shell_with_errors() -> Result<EditShell, String> {
    let shell = EditShell::new().map_err(|error| error.to_string())?;
    let path = shell.open("Notes.txt", "first line\nsecond line\n").map_err(|error| error.to_string())?;
    let source = shell.context.update(|app| ErrorListService::source(app, "Example")).map_err(str::to_owned)?;
    for (line, description) in [(1, "one"), (2, "two")] {
        source.add(ErrorListEntry {
            severity: Severity::Error,
            code: None,
            description: description.to_owned(),
            project: None,
            place: Some(EntryPlace { path: path.clone().into(), start: Some(SourcePosition { line, column: Some(4) }), end: None }),
            tool: None,
            help_address: None,
            explanation: None,
        });
    }
    source.publish();
    shell.context.run_until_parked();
    shell.context.executor().advance_clock(Duration::from_secs(1));
    shell.context.run_until_parked();
    Ok(shell)
}

/// Returns the descriptions of the selected entries.
fn selected(shell: &EditShell) -> Vec<Value> {
    let entries = shell.state("error-list.entries").get("entries").and_then(Value::as_array).cloned().unwrap_or_default();
    entries.iter().filter(|entry| entry["isSelected"] == json!(true)).map(|entry| entry["description"].clone()).collect()
}

/// Covers BUILDBASE-003, MENUBAR-024 and NOTDONE-001: the row of the View menu is no longer in the red and shows the window.
#[test]
fn run_when_the_view_menu_row_is_used_should_show_the_error_list() {
    // Arrange
    let mut shell = EditShell::new().expect("the workbench can be created");
    shell.run("window.close-tool-window", &[("toolWindow", "error-list")]);
    let menus = shell.state("shell.menus").as_array().cloned().unwrap_or_default();
    let view = menus.into_iter().find(|menu| menu.get("label") == Some(&json!("View"))).unwrap_or_default();
    let rows = view.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let row = rows.iter().find(|row| row.get("command") == Some(&json!("view.error-list"))).cloned().unwrap_or_default();

    // Act
    shell.run("view.error-list", &[]);
    shell.window.run_until_parked();

    // Assert
    assert_eq!((&row["label"], &row["shortcut"], &row["isImplemented"]), (&json!("Error List"), &json!("Ctrl+W, E"), &json!(true)), "rows: {rows:?}");
    assert_eq!(shell.state("shell.docking").get("active"), Some(&json!("error-list")));
    assert!(shell.window.debug_bounds("error-list-rows").is_some(), "the window is not drawn");
}

/// Covers ERRORLIST-025: in the list, Ctrl+A, the arrows and Delete are for the entries, and the open document stays as it is.
#[test]
fn press_when_the_error_list_has_the_focus_should_leave_the_document_alone() {
    // Arrange
    let mut shell = shell_with_errors().expect("the entries can be added");
    let before = shell.editor();
    shell.run("view.error-list", &[]);
    shell.window.run_until_parked();

    // Act
    shell.press("ctrl-a");
    let all = selected(&shell);
    shell.press("delete");
    shell.press("home");

    // Assert
    assert_eq!(all, [json!("one"), json!("two")]);
    assert_eq!(selected(&shell), [json!("one")]);
    assert_eq!((&shell.editor()["text"], &shell.editor()["caret"]), (&before["text"], &before["caret"]));
}

/// Covers ERRORLIST-026: after a double-click the caret is at the code and what is typed goes into the document.
#[test]
fn double_click_when_on_an_entry_should_let_the_user_type_at_its_place() {
    // Arrange
    let mut shell = shell_with_errors().expect("the entries can be added");
    let position = shell.window.debug_bounds("error-list-row-1").expect("the entry is drawn").center();

    // Act
    for click_count in [1, 2] {
        let (button, modifiers) = (MouseButton::Left, Modifiers::none());
        shell.window.simulate_event(MouseDownEvent { button, position, modifiers, click_count, first_mouse: false });
        shell.window.simulate_event(MouseUpEvent { button, position, modifiers, click_count });
        shell.window.run_until_parked();
    }
    shell.press("x");

    // Assert
    assert_eq!(shell.text(), "first line\nsecxond line\n");
}

/// Covers MENUBAR-030: while the list is in use, of the rows that act on what has the focus only Select All is enabled, because the list offers a command for
/// no other. The others refuse to run, and the document and the clipboard stay as they are.
#[test]
fn edit_menu_when_the_error_list_is_in_use_should_offer_select_all_only() {
    // Arrange
    let mut shell = shell_with_errors().expect("the entries can be added");
    shell.copy_to_clipboard("copied");
    shell.focus(Place::Document);
    let in_document = FOCUSED_COMMANDS.map(|command| is_enabled(&shell, command));
    let text = shell.text();

    // Act
    shell.run("view.error-list", &[]);
    shell.window.run_until_parked();
    let in_list = FOCUSED_COMMANDS.map(|command| is_enabled(&shell, command));
    let outcomes = FOCUSED_COMMANDS.map(|command| shell.run(command, &[]));

    // Assert
    assert_eq!(in_document, [Some(true); 6]);
    for ((command, is_row_enabled), outcome) in FOCUSED_COMMANDS.iter().zip(in_list).zip(outcomes) {
        let is_offered = *command == "edit.select-all";
        assert_eq!(is_row_enabled, Some(is_offered), "command: {command}");
        assert_eq!(outcome == CommandOutcome::Completed, is_offered, "command: {command}, outcome: {outcome:?}");
        assert!(is_offered || matches!(outcome, CommandOutcome::Failed { .. }), "command: {command}, outcome: {outcome:?}");
    }
    assert_eq!(selected(&shell), [json!("one"), json!("two")]);
    assert_eq!((shell.text(), shell.clipboard().as_deref()), (text, Some("copied")));
}

/// Covers MENUBAR-030: the open menu goes by where the focus was before, so its row Select All selects the entries.
#[test]
fn simulate_click_when_on_select_all_of_the_edit_menu_should_select_the_entries() {
    // Arrange
    let mut shell = shell_with_errors().expect("the entries can be added");
    let before = shell.editor();
    shell.run("view.error-list", &[]);
    shell.window.run_until_parked();

    // Act
    let was_drawn = shell.click("menu-strip-Edit");
    let was_row_drawn = shell.click("menu-0-row-16");

    // Assert
    assert!(was_drawn && was_row_drawn);
    assert_eq!(selected(&shell), [json!("one"), json!("two")]);
    assert_eq!(shell.editor()["selections"], before["selections"], "the text of the document was selected");
}

/// Covers MENUBAR-030: Select All acts on the document, and leaves the entries alone, when the command names it, when the user went back to it, and when the
/// list was closed.
#[test]
fn run_when_select_all_is_for_the_document_should_leave_the_entries_alone() {
    for case in ["named", "back in the document", "list closed"] {
        // Arrange
        let mut shell = shell_with_errors().expect("the entries can be added");
        let path = shell.state("shell.documents")["active"].as_str().unwrap_or_default().to_owned();
        shell.run("view.error-list", &[]);
        shell.window.run_until_parked();
        let in_use = (shell.state("shell.docking")["active"].clone(), is_enabled(&shell, "edit.select-all"));
        let selections = shell.editor()["selections"].clone();
        match case {
            "back in the document" => shell.focus(Place::Document),
            "list closed" => drop(shell.run("window.close-tool-window", &[("toolWindow", "error-list")])),
            _ => {}
        }
        let arguments: &[(&str, &str)] = if case == "named" { &[("path", &path)] } else { &[] };

        // Act
        let outcome = shell.run("edit.select-all", arguments);

        // Assert
        assert_eq!((in_use, outcome), ((json!("error-list"), Some(true)), CommandOutcome::Completed), "case: {case}");
        assert!(selected(&shell).is_empty(), "case: {case}");
        assert_ne!(shell.editor()["selections"], selections, "case: {case}, editor: {}", shell.editor());
    }
}
