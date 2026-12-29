//! Integration tests for keeping the bookmarks with the solution (BOOKMARK-050, BOOKMARK-051).

use std::{collections::BTreeMap, fs, path::PathBuf};

use rustide_user_interface::RenamedFiles;
use rustide_workspace::{RememberedBookmarks, fixtures::SolutionOnDisk};
use serde_json::json;

use crate::bookmarks_shell::{BookmarksShell, CART};

/// Returns the lines of the bookmarks that the state folder of the solution keeps.
fn kept_lines(shell: &BookmarksShell) -> Vec<u32> {
    let kept = RememberedBookmarks::read(&shell.files.state_folder()).unwrap_or_default();
    kept.bookmarks.iter().map(|bookmark| bookmark.place.line).collect()
}

/// Returns files with two bookmarks kept, on the lines 5 and 7 of `Shop/Cart.cs`.
fn files_with_kept() -> SolutionOnDisk {
    let files = SolutionOnDisk::new();
    files.write("Shop/Cart.cs", CART);
    let kept = |line: u32| json!({ "path": "Cart.cs", "line": line, "name": format!("Kept {line}") });
    files.remember("bookmarks.json", &json!({ "kind": "bookmarks", "format": 1, "bookmarks": [kept(5), kept(7)] }).to_string().into_bytes());
    files
}

/// Covers BOOKMARK-050: the bookmarks of a solution are there when it is opened, and gone with it.
#[test]
fn bookmarks_when_a_solution_is_opened_and_closed_should_come_and_go() {
    // Arrange
    let shell = BookmarksShell::without_solution(files_with_kept()).expect("the shell sets up");
    let before = shell.lines();

    // Act
    shell.open_solution();
    let opened = shell.bookmarks();
    shell.run("file.close-solution", &[]);

    // Assert
    assert_eq!(before, Vec::<u64>::new());
    assert_eq!(opened, [("Kept 5".to_owned(), 5), ("Kept 7".to_owned(), 7)]);
    assert_eq!(shell.lines(), Vec::<u64>::new());
    assert_eq!(kept_lines(&shell), [5, 7]);
}

/// Covers BOOKMARK-051: what is set while the file is read stays, behind what was kept.
#[test]
fn bookmarks_when_one_is_set_while_the_kept_ones_are_read_should_keep_both() {
    // Arrange
    let shell = BookmarksShell::without_solution(files_with_kept()).expect("the shell sets up");

    // Act
    shell.begin_opening();
    shell.set("Cart.cs", &[2]);
    shell.context.run_until_parked();

    // Assert
    let mut lines = shell.lines();
    lines.sort_unstable();
    assert_eq!(lines, [2, 5, 7]);
    let mut kept = kept_lines(&shell);
    kept.sort_unstable();
    assert_eq!(kept, [2, 5, 7]);
}

/// Covers BOOKMARK-050: they are kept where the files on the disk have them, and follow when the document is saved.
#[test]
fn write_when_a_document_has_unsaved_edits_should_keep_the_lines_of_the_file() {
    // Arrange
    let shell = BookmarksShell::new().expect("the shell sets up");
    shell.open("Cart.cs");
    shell.set("Cart.cs", &[5]);
    shell.select("Cart.cs", 0, 0);
    shell.run("editor.insert-text", &[("text", "// one\n")]);

    // Act
    shell.run_at("edit.enable-bookmark", "Cart.cs", 6);
    let unsaved = (shell.lines(), kept_lines(&shell));
    shell.run("file.save", &[]);

    // Assert
    assert_eq!(unsaved, (vec![6], vec![5]));
    assert_eq!(kept_lines(&shell), [6]);
}

/// Covers BOOKMARK-012 and FILEOP-078: the bookmarks go along with a file and a folder that get another name in Rustide, also when only the letter case
/// changes, and are kept under the new name.
#[test]
fn report_when_a_file_or_folder_is_renamed_should_keep_its_bookmarks() {
    // Arrange
    let shell = BookmarksShell::new().expect("the shell sets up");
    shell.files.write("Shop/Models/Item.cs", CART);
    shell.set("Cart.cs", &[5]);
    shell.set("Order.cs", &[3]);
    shell.set("Models/Item.cs", &[7]);

    // Act
    for (old, new) in [("Cart.cs", "Basket.cs"), ("Order.cs", "order.cs"), ("Models", "Entities")] {
        shell.context.update(|app| RenamedFiles::report(app, &shell.path(old), &shell.path(new)));
        shell.context.run_until_parked();
    }

    // Assert
    let kept = RememberedBookmarks::read(&shell.files.state_folder()).expect("the bookmarks are kept");
    let places: BTreeMap<PathBuf, u32> = kept.bookmarks.into_iter().map(|bookmark| (bookmark.path, bookmark.place.line)).collect();
    let expected = [("Basket.cs", 5), ("Entities/Item.cs", 7), ("order.cs", 3)].map(|(name, line)| (shell.path(name), line));
    assert_eq!(places, BTreeMap::from(expected));
}

/// Covers BOOKMARK-050: nothing is written into the user's files, and nothing is created where no bookmark was set.
#[test]
fn write_when_there_was_never_a_bookmark_should_create_nothing() {
    // Arrange
    let shell = BookmarksShell::new().expect("the shell sets up");
    shell.open("Cart.cs");

    // Act
    shell.run("file.save", &[]);
    shell.run("file.close-solution", &[]);

    // Assert
    assert!(!shell.files.state_folder().path().join("bookmarks.json").exists());
    assert_eq!(fs::read_to_string(shell.path("Cart.cs")).ok().as_deref(), Some(CART));
}

/// Covers BOOKMARK-050: without a solution bookmarks can be set too.
#[test]
fn toggle_when_no_solution_is_open_should_set_the_bookmark() {
    // Arrange
    let files = SolutionOnDisk::new();
    files.write("Shop/Cart.cs", CART);
    let shell = BookmarksShell::without_solution(files).expect("the shell sets up");

    // Act
    shell.set("Cart.cs", &[3]);

    // Assert
    assert_eq!(shell.lines(), [3]);
}

/// Covers BOOKMARK-051: a file that somebody else has written with nonsense is no bookmark, and does not stop later ones.
#[test]
fn open_when_the_kept_file_is_nonsense_should_begin_without_bookmarks() {
    // Arrange
    let files = SolutionOnDisk::new();
    files.write("Shop/Cart.cs", CART);
    files.remember("bookmarks.json", b"{\"kind\": \"bookmarks\", \"bookmarks\": [{\"path\": 5}, [");
    let shell = BookmarksShell::without_solution(files).expect("the shell sets up");

    // Act
    shell.open_solution();
    let opened = shell.lines();
    shell.set("Cart.cs", &[3]);

    // Assert
    assert_eq!(opened, Vec::<u64>::new());
    assert_eq!(kept_lines(&shell), [3]);
}
