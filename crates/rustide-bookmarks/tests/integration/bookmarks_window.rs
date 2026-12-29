//! Integration tests for the Bookmarks window (BOOKMARK-040 to BOOKMARK-046).

use rustide_commands::CommandOutcome;
use serde_json::Value;

use crate::bookmarks_shell::{BookmarksShell, draw};

/// Returns what the rows say in the column Name, with two spaces before those in a folder.
fn rows(shell: &BookmarksShell) -> Vec<String> {
    let window = shell.state("bookmarks.window");
    let line = |row: &Value| {
        let name = row.pointer("/texts/name").and_then(Value::as_str).unwrap_or_default();
        if row.get("level").and_then(Value::as_u64) == Some(1) { format!("  {name}") } else { name.to_owned() }
    };
    window.get("rows").and_then(Value::as_array).into_iter().flatten().map(line).collect()
}

/// Returns a shell with bookmarks on the lines 1, 3 and 5 of `Shop/Cart.cs` and the folders "A" and "B", with the path of the file.
#[expect(clippy::expect_used, reason = "a shell that cannot be set up must fail the test that works in it")]
fn shell_with_rows() -> (BookmarksShell, String) {
    let shell = BookmarksShell::new().expect("the shell sets up");
    shell.set("Cart.cs", &[1, 3, 5]);
    for name in ["A", "B"] {
        shell.run("bookmarks.new-folder", &[("name", name)]);
    }
    let path = shell.path("Cart.cs").to_string_lossy().into_owned();
    (shell, path)
}

/// Covers BOOKMARK-040 to BOOKMARK-042: the window has its toolbar, its columns, and a message without a bookmark.
#[test]
fn window_when_there_is_no_bookmark_should_say_so() {
    // Arrange
    let mut shell = BookmarksShell::new().expect("the shell sets up");
    let mut window = shell.open_window();

    // Act
    let outcome = shell.run("view.bookmark-window", &[]);
    draw(&mut window);

    // Assert
    let state = shell.state("bookmarks.window");
    let toolbar = state.get("toolbar").map_or_default(ToString::to_string);
    let places =
        ["edit.toggle-bookmark", "bookmarks.new-folder", "edit.previous-bookmark", "edit.next-bookmark", "edit.enable-all-bookmarks", "bookmarks.delete"]
            .map(|command| toolbar.find(&format!("\"{command}\"")));
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(state.get("message").and_then(Value::as_str), Some("There are no bookmarks."));
    assert!(places.iter().all(Option::is_some) && places.is_sorted(), "{toolbar}");
}

/// Covers BOOKMARK-042 and BOOKMARK-045: bookmarks go into folders at the place that is named, and folders before others.
#[test]
fn move_when_bookmarks_and_folders_are_dragged_should_put_them_there() {
    // Arrange
    let (shell, path) = shell_with_rows();
    let bookmark = |line: &'static str| [("file", path.clone()), ("line", line.to_owned())];
    let place = |line: &'static str, more: &[(&str, &str)]| {
        let named = bookmark(line);
        let pairs: Vec<(&str, &str)> = named.iter().map(|(name, value)| (*name, &**value)).chain(more.iter().copied()).collect();
        shell.run("bookmarks.move", &pairs)
    };

    // Act
    place("1", &[("into", "B")]);
    place("5", &[("into", "B"), ("after-file", &path), ("after-line", "1")]);
    let inside = rows(&shell);
    shell.run("bookmarks.move", &[("folder", "B"), ("before-folder", "A")]);
    place("5", &[]);
    let refused = place("3", &[("into", "A"), ("after-file", &path), ("after-line", "1")]);

    // Assert
    assert_eq!(inside, ["Bookmark 2", "A", "B", "  Bookmark 1", "  Bookmark 3"]);
    assert_eq!(rows(&shell), ["Bookmark 3", "Bookmark 2", "B", "  Bookmark 1", "A"]);
    assert!(matches!(refused, CommandOutcome::Failed { .. }), "{refused:?}");
}

/// Covers BOOKMARK-045: all selected bookmarks go with the one that is dragged.
#[test]
fn move_when_several_are_selected_should_take_all_of_them() {
    // Arrange
    let (shell, path) = shell_with_rows();
    shell.run("bookmarks.select-row", &[("file", &path), ("line", "1")]);
    shell.run("bookmarks.select-row", &[("file", &path), ("line", "5"), ("selection", "toggle")]);

    // Act
    shell.run("bookmarks.move", &[("file", &path), ("line", "5"), ("into", "A")]);

    // Assert
    assert_eq!(rows(&shell), ["Bookmark 2", "A", "  Bookmark 1", "  Bookmark 3", "B"]);
}

/// Covers BOOKMARK-043 and BOOKMARK-044: the selected bookmarks are switched and deleted, and a deleted folder leaves what is in it.
#[test]
fn switch_and_delete_when_rows_are_selected_should_act_on_them() {
    // Arrange
    let (shell, path) = shell_with_rows();
    let disabled = shell.offers("bookmarks.delete").0;
    shell.run("bookmarks.move", &[("file", &path), ("line", "1"), ("into", "A")]);
    shell.run("bookmarks.select-row", &[("folder", "A")]);

    // Act
    let label = shell.offers("bookmarks.switch-selected").1;
    shell.run("bookmarks.switch-selected", &[]);
    let switched = shell.enabled();
    shell.run("bookmarks.delete", &[]);
    let without_folder = rows(&shell);
    shell.run("bookmarks.select-row", &[("file", &path), ("line", "3")]);
    shell.run("bookmarks.delete", &[]);

    // Assert
    assert_eq!((disabled, label.as_str(), switched), (false, "Disable", vec![true, true, false]));
    assert_eq!(without_folder, ["Bookmark 2", "Bookmark 3", "Bookmark 1", "B"]);
    assert_eq!(rows(&shell), ["Bookmark 3", "Bookmark 1", "B"]);
}

/// Covers BOOKMARK-042 and BOOKMARK-043: a closed folder hides its bookmarks, and its check box says how many of them are on.
#[test]
fn toggle_folder_when_it_is_open_should_hide_what_is_inside() {
    // Arrange
    let (shell, path) = shell_with_rows();
    for line in ["1", "3"] {
        shell.run("bookmarks.move", &[("file", &path), ("line", line), ("into", "A")]);
    }
    shell.run("bookmarks.set-enabled", &[("file", &path), ("line", "1"), ("on", "false")]);

    // Act
    shell.run("bookmarks.toggle-folder", &[("folder", "a")]);

    // Assert
    let state = shell.state("bookmarks.window");
    assert_eq!(rows(&shell), ["Bookmark 3", "A", "B"]);
    assert_eq!(state.pointer("/rows/1/enabled").and_then(Value::as_str), Some("some"));
    shell.run("bookmarks.set-enabled", &[("folder", "A"), ("on", "true")]);
    assert_eq!(shell.enabled(), [true; 3]);
}

/// Covers BOOKMARK-044: names are changed, and those that cannot be used are refused.
#[test]
fn rename_when_a_name_is_given_should_take_it_or_say_why_not() {
    // Arrange
    let (shell, path) = shell_with_rows();
    let long = "a".repeat(101);

    // Act
    let taken = [
        shell.run("bookmarks.rename", &[("file", &path), ("line", "1"), ("name", " start ")]),
        shell.run("bookmarks.rename", &[("folder", "A"), ("name", "Work")]),
    ];
    let refused = [
        shell.run("bookmarks.rename", &[("folder", "B"), ("name", "WORK")]),
        shell.run("bookmarks.rename", &[("file", &path), ("line", "3"), ("name", &long)]),
        shell.run("bookmarks.rename", &[("file", &path), ("line", "3"), ("name", "")]),
    ];

    // Assert
    assert_eq!(taken, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert!(refused.iter().all(|outcome| matches!(outcome, CommandOutcome::Failed { .. })), "{refused:?}");
    assert_eq!(rows(&shell), ["start", "Bookmark 2", "Bookmark 3", "Work", "B"]);
}

/// Covers BOOKMARK-044: New Folder opens a text box in the window, Enter takes what was typed there, and Esc leaves the name.
#[test]
fn new_folder_when_the_user_types_a_name_should_take_it_with_enter() {
    // Arrange
    let mut shell = BookmarksShell::new().expect("the shell sets up");
    let mut window = shell.open_window();
    shell.run("view.bookmark-window", &[]);
    draw(&mut window);

    // Act
    shell.run("bookmarks.new-folder", &[]);
    draw(&mut window);
    draw(&mut window);
    let while_typing = shell.state("bookmarks.window").get("isRenaming").cloned();
    window.simulate_input("Later");
    window.simulate_keystrokes("enter");
    draw(&mut window);
    let taken = rows(&shell);
    shell.run("bookmarks.rename", &[("folder", "Later")]);
    draw(&mut window);
    draw(&mut window);
    window.simulate_input("Never");
    window.simulate_keystrokes("escape");
    draw(&mut window);

    // Assert
    assert_eq!((while_typing, taken), (Some(true.into()), vec!["Later".to_owned()]));
    assert_eq!((rows(&shell), shell.state("bookmarks.window").get("isRenaming").cloned()), (vec!["Later".to_owned()], Some(false.into())));
}

/// Covers BOOKMARK-043 and BOOKMARK-046: the menu of a row goes to its bookmark, and a folder is no place to go to.
#[test]
fn go_to_when_a_row_is_selected_should_open_its_file() {
    // Arrange
    let (shell, path) = shell_with_rows();
    shell.run("bookmarks.select-row", &[("folder", "A")]);
    let on_folder = shell.offers("bookmarks.go-to").0;
    shell.run("bookmarks.select-row", &[("file", &path), ("line", "3")]);

    // Act
    let outcome = shell.run("bookmarks.go-to", &[]);

    // Assert
    let menu = shell.state("bookmarks.window").get("contextMenu").map_or_default(ToString::to_string);
    assert_eq!((on_folder, outcome), (false, CommandOutcome::Completed));
    assert_eq!(shell.caret(), Some(("Cart.cs".to_owned(), 3)));
    assert!(["bookmarks.go-to", "bookmarks.rename", "bookmarks.switch-selected", "bookmarks.delete"].iter().all(|id| menu.contains(id)), "{menu}");
}

/// Covers BOOKMARK-042 and BOOKMARK-060: the state gives the first rows of many, and says how many there are.
#[test]
fn state_when_there_are_many_bookmarks_should_give_the_first_rows() {
    // Arrange
    let shell = BookmarksShell::new().expect("the shell sets up");
    shell.set("Closed.cs", &(1..=250).collect::<Vec<u32>>());

    // Act
    let state = shell.state("bookmarks.window");

    // Assert
    assert_eq!(state.get("rows").and_then(Value::as_array).map(Vec::len), Some(200));
    assert_eq!(state.get("rowCount").and_then(Value::as_u64), Some(250));
}
