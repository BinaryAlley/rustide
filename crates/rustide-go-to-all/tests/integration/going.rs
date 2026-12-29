//! Integration tests for going to a row (GOTOALL-009, GOTOALL-016 and the edge cases of the spec).

use std::fs;

use rustide_commands::CommandOutcome;
use serde_json::json;

use crate::go_shell::{CART, GO_TO_ALL, GO_TO_FILE, GO_TO_TEXT, GoShell, shop};

/// Covers GOTOALL-016: the box closes, the file is open, and the caret stands before the match with nothing selected.
#[test]
fn go_when_a_line_is_selected_should_put_the_caret_before_the_match() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    shell.run(GO_TO_TEXT, &[("text", "half")]);

    // Act
    let outcome = shell.run("go-to-all.go", &[]);

    // Assert
    let (document, caret) = (shell.active_document(), CART.find("half"));
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((shell.open_files(), &shell.go_to_all()["isOpen"]), (vec!["Cart.cs".to_owned()], &json!(false)));
    assert_eq!((&document["selection"]["anchor"], &document["selection"]["head"]), (&json!(caret), &json!(caret)), "{document}");
}

/// Covers GOTOALL-009 and GOTOALL-016: a file and a line, with and without a column.
#[test]
fn go_when_the_text_names_a_line_should_go_there() {
    for (text, before) in [("cart:3", "    int Total;"), ("cart(3,5)", "int Total;"), ("cart", "class Cart")] {
        // Arrange
        let files = shop();
        let shell = GoShell::new(&files).expect("the shell can be set up");
        shell.run(GO_TO_FILE, &[("text", text)]);

        // Act
        shell.run("go-to-all.go", &[]);

        // Assert
        assert_eq!(shell.active_document()["selection"]["head"], json!(CART.find(before)), "{text}");
    }
}

/// Covers the edge case "a file that was deleted": the box stays and says so, and so does the status bar.
#[test]
fn go_when_the_file_is_gone_should_keep_the_box_open_and_say_so() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    shell.run(GO_TO_FILE, &[("text", "price")]);
    fs::remove_file(files.path("Shop/Library/Price.cs")).expect("the file can be deleted");

    // Act
    shell.run("go-to-all.go", &[]);

    // Assert
    let state = shell.go_to_all();
    assert_eq!((&state["isOpen"], shell.open_files().len()), (&json!(true), 0));
    assert!(state["message"].as_str().is_some_and(|message| message.contains("Price.cs")), "{state}");
}

/// Without a row there is nowhere to go.
#[test]
fn go_when_nothing_was_found_should_fail_and_keep_the_box_open() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    shell.run(GO_TO_ALL, &[("text", "nothing has this name")]);

    // Act
    let outcome = shell.run("go-to-all.go", &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!(shell.go_to_all()["isOpen"], true);
}
