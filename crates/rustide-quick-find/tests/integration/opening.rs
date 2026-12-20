//! Integration tests for opening the box of Quick Find and for what it begins with (QUICKFIND-001, QUICKFIND-003, QUICKFIND-005, QUICKFIND-006).

use rustide_commands::CommandOutcome;
use serde_json::json;

use crate::{
    find_box::register_find_in_files,
    quick_find_shell::{BOXES, CLOSE, FIND_ALL, FIND_NEXT, FIND_NEXT_SELECTED, FIND_PREVIOUS, FIND_PREVIOUS_SELECTED, QUICK_FIND, QuickFindShell, SET_CHOICE},
};

/// A text with words, an empty line and a line of signs.
const SHOP: &str = "cart total\n\n-- ++\ntotal of cart\n";

/// Covers QUICKFIND-001, QUICKFIND-030 and QUICKFIND-042: without a box its document has an entry that says so, and opening it changes only that document's.
#[test]
fn quick_find_when_run_should_open_the_box_of_the_active_document_alone() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let other = shell.open("Other.txt", SHOP).expect("the file opens");
    let active = shell.open("Shop.txt", SHOP).expect("the file opens");
    let was_open = [&other, &active].map(|path| shell.box_of(path)["isOpen"].clone());

    // Act
    let outcome = shell.run(QUICK_FIND, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(was_open, [json!(false), json!(false)]);
    assert_eq!([&other, &active].map(|path| shell.box_of(path)["isOpen"].clone()), [json!(false), json!(true)]);
    assert_eq!(shell.state(BOXES).as_array().map(Vec::len), Some(2));
    assert_eq!(shell.active_box()["place"], "current-document");
    assert_eq!(shell.text(), SHOP, "the text does not change");
}

/// Covers QUICKFIND-003: the selected text if it is in one line, or else the word at the caret.
#[test]
fn quick_find_when_there_is_text_at_the_caret_should_begin_with_it() {
    let cases = [
        ("a selection in a word", 1..3, "ar"),
        ("a selection of two words", 0..10, "cart total"),
        ("a caret in a word", 7..7, "total"),
        ("a caret behind a word", 4..4, "cart"),
    ];
    for (case, selected, expected) in cases {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", SHOP).expect("the file opens");
        shell.select(selected.clone());

        // Act
        shell.run(QUICK_FIND, &[]);

        // Assert
        assert_eq!(shell.active_box()["text"], expected, "{case}");
        assert_eq!(shell.selection(), selected, "{case}: opening selects nothing else");
    }
}

/// Covers QUICKFIND-003 and QUICKFIND-006: where there is neither, the box begins with the last text, also in a document that had no box yet.
#[test]
fn quick_find_when_there_is_no_text_at_the_caret_should_begin_with_the_last_text() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.find("of cart");
    shell.run(FIND_NEXT, &[]);
    shell.open("Other.txt", SHOP).expect("the file opens");
    shell.place_caret(11);

    // Act
    shell.run(QUICK_FIND, &[]);

    // Assert
    assert_eq!(shell.active_box()["text"], "of cart");
}

/// Covers QUICKFIND-003 and QUICKFIND-040: the setting switches the filling off and on.
#[test]
fn quick_find_when_the_setting_to_fill_is_changed_should_follow_it() {
    for (is_on, expected) in [(false, "of cart"), (true, "cart")] {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", SHOP).expect("the file opens");
        shell.find("of cart");
        shell.run(CLOSE, &[]);
        shell.place_caret(0);
        shell.choose_setting("find.fill-from-editor", json!(is_on));

        // Act
        shell.run(QUICK_FIND, &[]);

        // Assert
        assert_eq!(shell.active_box()["text"], expected, "{is_on}");
    }
}

/// Covers QUICKFIND-003: the same again while the box is open takes the text anew.
#[test]
fn quick_find_when_the_box_is_open_should_take_the_text_at_the_caret_again() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.find("something else");
    shell.place_caret(7);

    // Act
    shell.run(QUICK_FIND, &[]);

    // Assert
    let shown = shell.active_box();
    assert_eq!((&shown["isOpen"], &shown["text"]), (&json!(true), &json!("total")), "{shown}");
}

/// Covers QUICKFIND-006: each box keeps its own text while the user is in another document, and the options are the same in all.
#[test]
fn quick_find_when_two_documents_have_a_box_should_keep_their_texts_apart_and_share_the_options() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let first = shell.open("First.txt", SHOP).expect("the file opens");
    shell.find("cart");
    let second = shell.open("Second.txt", SHOP).expect("the file opens");

    // Act
    shell.find("total");
    shell.choose("matchCase", "true");
    shell.run("window.activate-document", &[("path", &first)]);

    // Assert
    let (of_first, of_second) = (shell.box_of(&first), shell.box_of(&second));
    assert_eq!([&of_first["isOpen"], &of_second["isOpen"]], [true, true]);
    assert_eq!([&of_first["text"], &of_second["text"]], ["cart", "total"]);
    assert_eq!([&of_first["matchCase"], &of_second["matchCase"]], [true, true]);
}

/// Covers QUICKFIND-006: the box closes with its document.
#[test]
fn close_document_when_its_box_is_open_should_close_the_box_for_good() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let path = shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.find("cart");
    let was_open = shell.box_of(&path)["isOpen"].clone();

    // Act
    shell.run("window.close-document", &[]);

    // Assert
    assert_eq!(was_open, true);
    assert_eq!(shell.state(BOXES), json!([]));
    shell.run("file.open-file", &[("path", &path)]);
    assert_eq!(shell.box_of(&path)["isOpen"], false);
}

/// Covers QUICKFIND-001: without a document the user gets the window of Find in Files, once, and an agent the answer that no document is open.
#[test]
fn quick_find_when_no_document_is_open_should_open_find_in_files_for_the_user_alone() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let commands_run = register_find_in_files(&shell).expect("the commands are free");

    // Act
    let by_an_agent = shell.run_as_an_agent(QUICK_FIND, &[]);
    let run_for_the_agent = commands_run.take();
    let by_the_user = shell.run(QUICK_FIND, &[]);

    // Assert
    assert!(matches!(by_an_agent, CommandOutcome::Failed { .. }), "{by_an_agent:?}");
    assert_eq!((run_for_the_agent, by_the_user), (Vec::new(), CommandOutcome::Completed));
    assert_eq!(commands_run.take(), ["edit.find-in-files"]);
}

/// Covers QUICKFIND-006: there is nothing to search in without a document.
#[test]
fn is_enabled_when_no_document_is_open_should_be_off_for_every_command_of_quick_find() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let commands = [QUICK_FIND, FIND_NEXT, FIND_PREVIOUS, FIND_NEXT_SELECTED, FIND_PREVIOUS_SELECTED, FIND_ALL, CLOSE];

    // Act
    let enabled: Vec<&str> = commands.into_iter().filter(|command| shell.is_enabled(command)).collect();

    // Assert
    assert_eq!(enabled, Vec::<&str>::new());
    assert!(matches!(shell.run(FIND_NEXT, &[("text", "cart")]), CommandOutcome::Failed { .. }));
    assert!(matches!(shell.run(SET_CHOICE, &[("choice", "text"), ("value", "cart")]), CommandOutcome::Failed { .. }));
    shell.open("Shop.txt", SHOP).expect("the file opens");
    assert!(shell.is_enabled(QUICK_FIND) && shell.is_enabled(FIND_NEXT), "a document is open now");
}

/// Covers QUICKFIND-041: everything works without a window.
#[test]
fn quick_find_when_rustide_has_no_window_should_find_all_the_same() {
    // Arrange
    let shell = QuickFindShell::headless().expect("the shell can be set up");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.find("total");

    // Act
    shell.run(FIND_NEXT, &[]);

    // Assert
    assert_eq!(shell.numbers(), (json!(1), json!(2)));
    assert_eq!(shell.selection(), 5..10);
    assert_eq!(shell.run(CLOSE, &[]), CommandOutcome::Completed);
    assert_eq!(shell.active_box()["isOpen"], false);
}
