//! Integration tests for the Output window in the [`rustide::Workbench`]: where it is at first, its row in the View menu, and going to the code with the real
//! editor (specs/build/output-window.md, specs/build/shared-behavior.md).

use std::time::Duration;

use rustide_user_interface::OutputService;
use rustide_workspace::{FilePlace, OutputEntry, OutputMessage, Severity};
use serde_json::{Value, json};

use crate::edit_shell::EditShell;

/// Returns the children of `node`, a part of the docked layout, with the share of it that each takes.
fn children_of(node: &Value) -> Vec<(f64, Value)> {
    let children = node.get("children").and_then(Value::as_array).cloned().unwrap_or_default();
    let weight = |child: &Value| child.get("weight").and_then(Value::as_f64).unwrap_or_default();
    let total: f64 = children.iter().map(weight).sum();
    children.iter().map(|child| (weight(child) / total, child.get("node").cloned().unwrap_or_default())).collect()
}

/// Returns whether `node`, a part of the docked layout, holds the tool window `id`, or the document well when `id` is `None`.
fn holds(node: &Value, id: Option<&str>) -> bool {
    let is_here = match id {
        Some(id) => node.get("windows").and_then(Value::as_array).is_some_and(|windows| windows.contains(&json!(id))),
        None => node.get("kind") == Some(&json!("documentWell")),
    };
    is_here || children_of(node).iter().any(|(_, child)| holds(child, id))
}

/// Returns the smallest part of the docked layout `node` that holds both the document well and the Output window.
fn around_the_well_and_output(node: &Value) -> Value {
    let inner = children_of(node).into_iter().find(|(_, child)| holds(child, None) && holds(child, Some("output")));
    inner.map_or_else(|| node.clone(), |(_, child)| around_the_well_and_output(&child))
}

/// Covers BUILDBASE-002, OUTPUT-001 and DOCK-036: in the default layout the window is under the document well with 30 % of the height, and left of the Solution
/// Explorer, which reaches down beside it. Its tab group with the Error List is tested where both windows are.
#[test]
fn create_when_called_should_dock_the_output_window_under_the_documents() {
    // Arrange
    let shell = EditShell::new().expect("the workbench can be created");
    let layout = |read: &EditShell| read.state("shell.docking").pointer("/layout/docked").cloned().unwrap_or_default();

    for step in ["at the start", "after a reset"] {
        // Act
        if step == "after a reset" {
            shell.run("window.close-tool-window", &[("toolWindow", "output")]);
            shell.run("window.reset-window-layout", &[]);
        }
        let docked = layout(&shell);

        // Assert
        assert!(holds(&docked, Some("output")), "{step}: {docked}");
        let column = around_the_well_and_output(&docked);
        assert_eq!(column.get("axis"), Some(&json!("column")), "{step}: {docked}");
        assert!(!holds(&column, Some("solution-explorer")), "{step}: the Solution Explorer is above or below the window: {docked}");
        let parts = children_of(&column);
        let well = parts.iter().position(|(_, part)| holds(part, None));
        let output = parts.iter().position(|(_, part)| holds(part, Some("output")));
        assert!(well < output, "{step}: {docked}");
        let share = output.and_then(|index| parts.get(index)).map_or(0.0, |(share, _)| *share);
        assert!((share - 0.3).abs() < 0.001, "{step}: the window takes {share} of the height");
    }
}

/// Covers BUILDBASE-003, BUILDBASE-055, MENUBAR-024 and NOTDONE-001: the row of the View menu is implemented and shows the window.
#[test]
fn run_when_the_view_menu_row_is_used_should_show_and_activate_the_output_window() {
    // Arrange
    let mut shell = EditShell::new().expect("the workbench can be created");
    shell.run("window.close-tool-window", &[("toolWindow", "output")]);
    let menus = shell.state("shell.menus").as_array().cloned().unwrap_or_default();
    let view = menus.into_iter().find(|menu| menu.get("label") == Some(&json!("View"))).unwrap_or_default();
    let rows = view.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let row = rows.iter().find(|row| row.get("command") == Some(&json!("view.output"))).cloned().unwrap_or_default();

    // Act
    shell.run("view.output", &[]);

    // Assert
    assert_eq!((&row["label"], &row["shortcut"], &row["isImplemented"]), (&json!("Output"), &json!("Ctrl+W, O"), &json!(true)), "rows: {rows:?}");
    assert_eq!(shell.state("shell.docking").get("active"), Some(&json!("output")));
    assert!(shell.window.debug_bounds("output-text").is_some(), "the window is not drawn");
}

/// Covers MENUBAR-030 for OUTPUT-030 and OUTPUT-031: in the Output window, Copy and Select All of the Edit menu act on its text, and what would change a text
/// is disabled. The open document stays as it is.
#[test]
fn edit_menu_when_the_output_window_is_in_use_should_copy_its_text_and_change_nothing() {
    // Arrange
    let shell = EditShell::new().expect("the workbench can be created");
    shell.open("Notes.txt", "the document").expect("the file can be written");
    shell.copy_to_clipboard("from elsewhere");
    let output = shell.context.update(|app| OutputService::register(app, "Example")).expect("the name is new");
    output.append([OutputEntry { text: "the output".to_owned(), project_number: None, message: None }]);
    shell.run("view.output", &[]);
    shell.context.executor().advance_clock(Duration::from_secs(1));
    shell.window.run_until_parked();

    // Act
    shell.run("edit.select-all", &[]);
    let rows = shell.edit_menu();
    shell.run("edit.copy", &[]);

    // Assert
    let is_enabled = |command: &str| rows.iter().find(|row| row.get("command") == Some(&json!(command))).and_then(|row| row.get("isEnabled")).cloned();
    for (command, expected) in [("edit.copy", true), ("edit.select-all", true), ("edit.cut", false), ("edit.paste", false), ("edit.delete", false)] {
        assert_eq!(is_enabled(command), Some(json!(expected)), "{command}");
    }
    assert_eq!(shell.clipboard().as_deref(), Some("the output"));
    assert_eq!(shell.text(), "the document");
}

/// Covers OUTPUT-052: after edits in the open document, a message goes to where its code is now.
#[test]
fn press_when_the_document_was_edited_since_should_go_to_where_the_code_is_now() {
    // Arrange
    let mut shell = EditShell::new().expect("the workbench can be created");
    let path = shell.open("Notes.txt", "one\ntwo\nthree\n").expect("the file can be written");
    let output = shell.context.update(|app| OutputService::register(app, "Example")).expect("the name is new");
    let place = FilePlace { path: path.into(), line: 3, column: Some(2) };
    output.append([OutputEntry {
        text: "broken".to_owned(),
        project_number: None,
        message: Some(OutputMessage { severity: Severity::Error, place: Some(place) }),
    }]);
    shell.run("editor.set-selection", &[("anchor", "0")]);
    shell.run("editor.insert-text", &[("text", "new\nlines\n")]);
    shell.run("view.output", &[]);
    shell.context.executor().advance_clock(Duration::from_secs(1));
    shell.window.run_until_parked();

    // Act
    shell.press("ctrl-home enter");

    // Assert
    assert_eq!(shell.editor().get("caret"), Some(&json!({ "line": 5, "character": 2 })));
    shell.press("shift-right");
    let selection = shell.editor().get("selection").cloned().unwrap_or_default();
    assert_ne!(selection.get("anchor"), selection.get("head"), "the editor does not have the focus");
}

/// Returns the tab groups in `node`, a part of the docked layout: the identifiers of their tool windows, left to right.
fn groups_of(node: &Value) -> Vec<Value> {
    let here = node.get("windows").cloned();
    here.into_iter().chain(children_of(node).iter().flat_map(|(_, child)| groups_of(child))).collect()
}

/// Covers BUILDBASE-002: the Error List and the Output window share a tab group, in this order.
#[test]
fn create_when_called_should_put_the_output_window_behind_the_error_list_in_one_group() {
    // Arrange
    let shell = EditShell::new().expect("the workbench can be created");
    let groups = |read: &EditShell| groups_of(&read.state("shell.docking").pointer("/layout/docked").cloned().unwrap_or_default());

    // Act
    let at_the_start = groups(&shell);
    for window in ["error-list", "output"] {
        shell.run("window.close-tool-window", &[("toolWindow", window)]);
    }
    shell.run("view.output", &[]);
    shell.run("view.error-list", &[]);
    let after_returning = groups(&shell);

    // Assert
    let expected = json!(["error-list", "output"]);
    assert!(at_the_start.contains(&expected), "groups: {at_the_start:?}");
    assert!(after_returning.iter().any(|group| group.as_array().is_some_and(|windows| windows.len() == 2)), "groups: {after_returning:?}");
}
