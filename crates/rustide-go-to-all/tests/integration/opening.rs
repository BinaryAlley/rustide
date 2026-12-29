//! Integration tests for opening and closing the box and what stands in it at first (GOTOALL-001, GOTOALL-004, GOTOALL-005, GOTOALL-017).

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::go_shell::{GO_TO_ALL, GO_TO_FILE, GO_TO_TEXT, GoShell, shop};

/// The command that lists the files that were open last.
const GO_TO_RECENT_FILE: &str = "edit.go-to-recent-file";

/// The commands that open the box, each with its filter.
const OPENERS: [(&str, Option<&str>); 7] = [
    (GO_TO_ALL, None),
    (GO_TO_FILE, Some("files")),
    ("edit.go-to-type", Some("types")),
    ("edit.go-to-member", Some("members")),
    (GO_TO_TEXT, Some("text")),
    (GO_TO_RECENT_FILE, Some("recent-files")),
    ("edit.go-to-symbol", Some("symbols")),
];

/// Covers GOTOALL-001, GOTOALL-019, GOTOALL-024 and GOTOALL-025.
#[test]
fn run_when_a_command_opens_the_box_should_turn_its_filter_on() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");

    for (command, filter) in OPENERS {
        // Act
        let outcome = shell.run(command, &[("text", "cart")]);

        // Assert
        let state = shell.go_to_all();
        assert_eq!(outcome, CommandOutcome::Completed, "{command}");
        assert_eq!((&state["isOpen"], &state["filter"]), (&json!(true), &json!(filter)), "{command}");
        assert!(state["text"].as_str().is_some_and(|text| text.ends_with("cart")), "{command}: {state}");
        shell.run("go-to-all.close", &[]);
        assert_eq!(shell.go_to_all()["isOpen"], false, "{command}");
    }
}

/// Covers GOTOALL-001: without a solution there is nothing to search.
#[test]
fn run_when_no_solution_is_open_should_be_disabled_and_fail() {
    // Arrange
    let shell = GoShell::empty(None).expect("the shell can be set up");

    for (command, _) in OPENERS {
        // Act
        let outcome = shell.run(command, &[("text", "cart")]);

        // Assert
        assert!(!shell.is_enabled(command), "{command}");
        assert!(!matches!(outcome, CommandOutcome::Completed), "{command}: {outcome:?}");
        assert_eq!(shell.go_to_all()["isOpen"], false, "{command}");
    }
}

/// Covers GOTOALL-004: the word at the caret, also with the caret directly behind it, and else what was searched last with the row that was chosen.
#[test]
fn run_when_no_text_is_given_should_take_the_word_at_the_caret_or_else_the_last_search() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    let cart = files.path("Shop/App/Cart.cs");
    shell.open(&cart);
    let mut texts = Vec::new();

    // Act
    for caret in [7, 10] {
        shell.select(&cart, caret, caret);
        shell.run(GO_TO_ALL, &[]);
        texts.push(shell.go_to_all()["text"].clone());
        shell.run("go-to-all.select-row", &[("row", "1")]);
        shell.run("go-to-all.close", &[]);
    }
    // Between the brace and the end of its line there is no word.
    shell.select(&cart, 12, 12);
    shell.run(GO_TO_ALL, &[]);

    // Assert
    texts.push(shell.go_to_all()["text"].clone());
    assert_eq!(texts, ["Cart", "Cart", "Cart"]);
    assert_eq!(shell.selected(), Some(1), "the row chosen before is selected again");
}

/// Covers GOTOALL-005: the files that were open, the last one first, without the active document.
#[test]
fn run_when_there_is_no_text_should_list_the_files_opened_last() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    for file in ["Shop/App/Cart.cs", "Shop/Library/Price.cs", "Shop/App/CartView.cs"] {
        shell.open(&files.path(file));
    }

    // Act
    shell.run(GO_TO_ALL, &[("text", "")]);

    // Assert
    let expected = ["Price.cs", "Cart.cs"].map(|name| ("recent-file".to_owned(), name.to_owned()));
    assert_eq!((shell.rows(), shell.selected()), (expected.to_vec(), Some(0)));
    shell.run("go-to-all.set-filter", &[("filter", "files")]);
    assert!(shell.rows().is_empty(), "with a filter and no text nothing is listed");
}

/// Covers GOTOALL-024: the list is there without a text, also with the caret in a word, and a text leaves the files that match it.
#[test]
fn run_when_recent_files_are_asked_for_should_list_them_and_narrow_them_by_the_text() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    let last = files.path("Shop/App/CartView.cs");
    for file in ["Shop/App/Cart.cs", "Shop/Library/Price.cs", "Shop/App/CartView.cs"] {
        shell.open(&files.path(file));
    }
    shell.select(&last, 7, 7);

    // Act
    shell.run(GO_TO_RECENT_FILE, &[]);
    let listed = shell.rows();
    shell.run("go-to-all.set-text", &[("text", "r:car")]);
    let narrowed = shell.rows();
    shell.run("go-to-all.set-text", &[("text", "r:nothing-like-it")]);

    // Assert
    let recent = |names: &[&str]| -> Vec<(String, String)> { names.iter().map(|name| ("recent-file".to_owned(), (*name).to_owned())).collect() };
    assert_eq!((listed, narrowed), (recent(&["Price.cs", "Cart.cs"]), recent(&["Cart.cs"])));
    assert!(shell.rows().is_empty(), "no other file is searched");
}

/// Covers GOTOALL-017: closing changes nothing in the documents.
#[test]
fn close_when_the_box_is_open_should_leave_the_documents_as_they_were() {
    // Arrange
    let files = shop();
    let shell = GoShell::new(&files).expect("the shell can be set up");
    let cart = files.path("Shop/App/Cart.cs");
    shell.open(&cart);
    shell.select(&cart, 20, 20);
    let before = shell.active_document();
    shell.run(GO_TO_ALL, &[("text", "price")]);

    // Act
    let outcome = shell.run("go-to-all.close", &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!((shell.active_document(), shell.open_files()), (before, vec!["Cart.cs".to_owned()]));
    assert_eq!(shell.go_to_all()["rows"], Value::Array(Vec::new()));
    assert!(!shell.is_enabled("go-to-all.close"), "it is closed already");
}

/// Another solution closes the box and forgets what was searched and opened.
#[test]
fn open_load_when_another_solution_opens_should_close_the_box_and_forget_the_search() {
    // Arrange
    let (files, others) = (shop(), shop());
    let shell = GoShell::new(&files).expect("the shell can be set up");
    shell.run(GO_TO_ALL, &[("text", "price")]);

    // Act
    shell.open_solution(&others);

    // Assert
    assert_eq!(shell.go_to_all()["isOpen"], false);
    shell.run(GO_TO_ALL, &[]);
    let state = shell.go_to_all();
    assert_eq!((&state["text"], &state["rowCount"]), (&json!(""), &json!(0)));
}
