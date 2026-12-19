//! Integration tests for the keyboard focus after the Solution Explorer or the last document of the [`rustide::Workbench`] closes, with the real text editor
//! (DOCK-044).

use serde_json::json;

use crate::edit_shell::{EditShell, Place};

/// Returns whether the Solution Explorer is open.
pub(crate) fn is_explorer_open(shell: &EditShell) -> bool {
    let tool_windows = shell.state("shell.docking").get("toolWindows").cloned().unwrap_or_default();
    tool_windows
        .as_array()
        .into_iter()
        .flatten()
        .any(|window| window.get("id") == Some(&json!("solution-explorer")) && window.get("isOpen") == Some(&json!(true)))
}

/// Covers DOCK-044: wherever in the Solution Explorer the focus was, typing goes into the document afterwards, and not into the search box that is gone.
#[test]
fn press_when_the_solution_explorer_closed_should_type_in_the_document() {
    for place in [Place::Tree, Place::SearchBox] {
        // Arrange
        let mut shell = EditShell::new().expect("the workbench can be created");
        shell.open("Notes.txt", "text").expect("the file can be written");
        shell.focus(place);

        // Act
        shell.press("shift-escape");
        shell.press("a");

        // Assert
        assert!(!is_explorer_open(&shell), "{place:?}");
        assert_eq!(shell.text(), "atext", "{place:?}");
        assert_eq!(shell.search_text(), "", "{place:?}");
    }
}

/// Covers DOCK-044 and MENUBAR-026: with nothing else to work in, the shortcut brings the Solution Explorer back.
#[test]
fn press_when_everything_is_closed_should_still_run_shortcuts() {
    for place in [Place::Tree, Place::SearchBox, Place::Document] {
        // Arrange
        let mut shell = EditShell::new().expect("the workbench can be created");
        if place == Place::Document {
            shell.open("Notes.txt", "text").expect("the file can be written");
            shell.run("window.close-tool-window", &[("toolWindow", "solution-explorer")]);
        }
        shell.focus(place);

        // Act
        shell.press(if place == Place::Document { "ctrl-f4" } else { "shift-escape" });
        let was_open = is_explorer_open(&shell);
        shell.press("ctrl-w s");

        // Assert
        assert!(!was_open, "{place:?}");
        assert!(is_explorer_open(&shell), "{place:?}: the shortcut did nothing");
    }
}
