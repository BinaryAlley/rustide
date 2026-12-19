//! Integration tests for what becomes of a search when the text changes while the box is open (QUICKFIND-018).

use serde_json::json;

use crate::quick_find_shell::{FIND_NEXT, QuickFindShell, lines_with, places_of};

/// Covers QUICKFIND-018: typing, Undo and Redo are counted, and neither the caret nor the view goes anywhere for it.
#[test]
fn insert_text_when_the_box_is_open_should_count_again_and_move_nothing_else() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let text = lines_with(900, "hay", &[(2, "needle"), (800, "needle")]);
    shell.open("Long.txt", &text).expect("the file opens");
    shell.find("needle");
    shell.focus_document();
    let middle = places_of("\nhay", &text)[400].start;
    shell.place_caret(middle);
    let view = shell.first_visible_line();

    // Act
    shell.run("editor.insert-text", &[("text", "needle")]);
    let typed = (shell.numbers().1, shell.selection(), shell.first_visible_line());
    shell.run("edit.undo", &[]);
    let undone = (shell.numbers().1, shell.first_visible_line());
    shell.run("edit.redo", &[]);
    let redone = (shell.numbers().1, shell.first_visible_line());

    // Assert
    assert!(view > 1, "the view is in the middle of the text");
    assert_eq!(typed, (json!(3), middle + 6..middle + 6, view));
    assert_eq!((undone, redone), ((json!(2), view), (json!(3), view)));
}

/// Covers QUICKFIND-018: an edit inside a match takes it away, and Find Next goes by the text as it is.
#[test]
fn delete_when_the_box_is_open_should_leave_out_the_match_that_is_gone() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let text = "cart one\ncart two\ncart three\n";
    shell.open("Shop.txt", text).expect("the file opens");
    shell.find("cart");
    shell.focus_document();
    shell.place_caret(places_of("cart", text)[1].start + 1);

    // Act
    shell.run("edit.delete", &[]);

    // Assert
    assert_eq!(shell.numbers().1, json!(2));
    shell.run(FIND_NEXT, &[]);
    assert_eq!(shell.selection(), places_of("cart", &shell.text())[1]);
}

/// Covers QUICKFIND-018 for an agent that edits the document in which the user has a box.
#[test]
fn insert_text_when_an_agent_runs_it_should_count_again_in_the_box_of_the_user() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let path = shell.open("Shop.txt", "cart one\n").expect("the file opens");
    shell.find("cart");
    shell.open("Other.txt", "one\n").expect("the file opens");

    // Act
    shell.run_as_an_agent("editor.insert-text", &[("path", &path), ("text", "cart ")]);

    // Assert
    let shown = shell.box_of(&path);
    assert_eq!((&shown["isOpen"], &shown["text"], &shown["matchCount"]), (&json!(true), &json!("cart"), &json!(2)), "{shown}");
}
