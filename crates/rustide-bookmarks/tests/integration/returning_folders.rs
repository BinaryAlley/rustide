//! Integration tests for the folders of the Bookmarks window that are closed again with a solution (specs/shell/solution-folder-state.md, SOLSTATE-043).

use rustide_user_interface::RememberedWindows;
use serde_json::Value;

use crate::bookmarks_shell::BookmarksShell;

/// Returns whether each folder is open, top down.
fn open_folders(shell: &BookmarksShell) -> Vec<bool> {
    let window = shell.state("bookmarks.window");
    let rows = window.get("rows").and_then(Value::as_array).into_iter().flatten();
    rows.filter_map(|row| row.get("isExpanded").and_then(Value::as_bool)).collect()
}

/// Covers SOLSTATE-043: a folder that was closed is closed again when the bookmarks were read, and the others are open.
#[test]
fn open_when_a_folder_was_closed_should_close_it_again() {
    // Arrange
    let shell = BookmarksShell::new().expect("the shell sets up");
    shell.context.update(RememberedWindows::start);
    shell.run("file.close-solution", &[]);
    shell.open_solution();
    shell.set("Cart.cs", &[3]);
    for name in ["Later", "Now"] {
        shell.run("bookmarks.new-folder", &[("name", name)]);
    }
    shell.run("bookmarks.toggle-folder", &[("folder", "Later")]);
    let before = open_folders(&shell);

    // Act
    shell.run("file.close-solution", &[]);
    let closed = open_folders(&shell);
    shell.open_solution();

    // Assert
    assert_eq!(before, [false, true]);
    assert_eq!(closed, Vec::<bool>::new());
    assert_eq!(open_folders(&shell), before);
}
