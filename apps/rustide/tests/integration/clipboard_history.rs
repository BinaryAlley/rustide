//! Behavior tests of the clipboard history and of Insert File As Text in the real workbench (specs/shell/menu-bar.md, MENUBAR-057, MENUBAR-063 and
//! MENUBAR-065).

use std::fs;

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::edit_shell::{EditShell, Place};

/// The command that opens the history.
const SHOW: &str = "edit.show-clipboard-history";

/// The command that inserts a file.
const INSERT: &str = "edit.insert-file-as-text";

/// Returns the recorded texts, the newest first.
fn recorded(shell: &EditShell) -> Vec<String> {
    let entries = shell.state("edit.clipboard-history").get("entries").and_then(Value::as_array).cloned().unwrap_or_default();
    entries.iter().filter_map(|entry| entry.get("text")?.as_str().map(str::to_owned)).collect()
}

/// Returns whether the row of the Edit menu that runs `command` is enabled.
fn is_row_enabled(shell: &EditShell, command: &str) -> Option<bool> {
    shell.edit_menu().iter().find(|row| row.get("command") == Some(&json!(command)))?.get("isEnabled")?.as_bool()
}

/// Covers MENUBAR-057: what is copied in a text field and in Solution Explorer is in the history beside what the editor copies, and what another program has
/// put on the clipboard is not.
#[test]
fn copy_when_done_in_different_places_should_record_each_text() {
    // Arrange
    let mut shell = EditShell::new().expect("the shell can be set up");
    shell.open("Notes.txt", "from the editor").expect("the file opens");
    shell.run("edit.select-all", &[]);

    // Act
    shell.run("edit.copy", &[]);
    shell.copy_to_clipboard("from elsewhere");
    shell.focus(Place::SearchBox);
    shell.window.simulate_input("from the box");
    shell.press("ctrl-a");
    shell.press("ctrl-c");

    // Assert
    assert_eq!(recorded(&shell), ["from the box", "from the editor"]);
}

/// Covers MENUBAR-063 and MENUBAR-065: both rows are enabled in a document, also with an empty history, and disabled in a text field and a tool window, where
/// the keys do nothing.
#[test]
fn edit_menu_when_the_focus_moves_should_enable_both_rows_in_a_document_only() {
    for (place, is_enabled) in [(Place::Document, true), (Place::SearchBox, false), (Place::Tree, false)] {
        // Arrange
        let mut shell = EditShell::new().expect("the shell can be set up");
        shell.open("Notes.txt", "text").expect("the file opens");

        // Act
        shell.focus(place);

        // Assert
        assert_eq!([SHOW, INSERT].map(|command| is_row_enabled(&shell, command)), [Some(is_enabled); 2], "enabled: {is_enabled}");
        shell.press("ctrl-shift-v");
        assert_eq!(shell.state("edit.clipboard-history").get("isOpen"), Some(&json!(false)), "enabled: {is_enabled}");
        assert_eq!(shell.text(), "text", "enabled: {is_enabled}");
    }
}

/// Covers MENUBAR-065: the workbench hands in the dialog of the operating system, and the file that is chosen there goes into the document.
#[test]
fn insert_file_as_text_when_a_file_is_chosen_in_the_dialog_should_insert_it() {
    // Arrange
    let shell = EditShell::new().expect("the shell can be set up");
    shell.open("Notes.txt", "text").expect("the file opens");
    shell.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    let file = shell.folder().join("Insert.txt");
    fs::write(&file, "file ").expect("the file can be written");

    // Act
    let outcome = shell.run(INSERT, &[]);
    let is_asked = shell.context.did_prompt_for_paths();
    shell.context.simulate_path_prompt_response(|_| Some(vec![file.clone()]));
    shell.settle();

    // Assert
    assert_eq!((outcome, is_asked), (CommandOutcome::Completed, true));
    assert_eq!(shell.text(), "file text");
}
