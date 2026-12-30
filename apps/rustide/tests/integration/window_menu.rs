//! Tests for the Window menu of the whole workbench, whose first rows come with the editor and the others with the shell (DOCK-037).

use serde_json::{Value, json};

use crate::edit_shell::{EditShell, Place};

/// Returns the label of each row of the Window menu above the second separator and whether it can be chosen, with an empty label for a separator.
fn first_rows(shell: &EditShell) -> Vec<(String, bool)> {
    let menus = shell.state("shell.menus").as_array().cloned().unwrap_or_default();
    let window = menus.into_iter().find(|menu| menu.get("label") == Some(&json!("Window"))).unwrap_or_default();
    let rows = window.get("rows").and_then(Value::as_array).cloned().unwrap_or_default();
    let read = |row: &Value| {
        let label = row.get("label").and_then(Value::as_str).unwrap_or_default().to_owned();
        (label, row.get("isEnabled").and_then(Value::as_bool).unwrap_or_default())
    };
    rows.iter()
        .map(read)
        .scan(0, |separators, row| {
            *separators += usize::from(row.0.is_empty());
            (*separators < 2).then_some(row)
        })
        .collect()
}

/// Covers DOCK-037 and SPLIT-034: New Window, Split and Split Side by Side stand above the rows that move the window, and cannot be chosen while the user works
/// in a tool window.
#[test]
fn window_menu_when_the_user_goes_from_a_document_to_a_tool_window_should_turn_the_first_rows_off() {
    // Arrange
    let mut shell = EditShell::new().expect("the workbench opens");
    shell.open("notes.txt", "one\ntwo\n").expect("the file opens");

    // Act
    let in_the_document = first_rows(&shell);
    shell.focus(Place::Tree);
    let in_the_tree = first_rows(&shell);

    // Assert
    let row = |label: &str, is_enabled: bool| (label.to_owned(), is_enabled);
    let above = |is_enabled: bool| [row("New Window", is_enabled), row("Split", is_enabled), row("Split Side by Side", is_enabled), row("", false)];
    assert_eq!(in_the_document, [&above(true)[..], &[row("Float", true), row("Dock", false), row("Auto Hide", false)]].concat());
    let place = [row("Float", true), row("Dock", false), row("Dock as Tabbed Document", true), row("Auto Hide", true), row("Close", true)];
    assert_eq!(in_the_tree, [&above(false)[..], &place].concat());
}
