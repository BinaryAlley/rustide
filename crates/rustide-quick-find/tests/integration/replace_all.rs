//! Integration tests for Replace All in the box (QUICKFIND-021).

use serde_json::json;

use crate::{
    quick_find_shell::{QuickFindShell, lines_with, places_of},
    replace_shell::{REDO, REPLACE_ALL, UNDO, is_unsaved, open_to_replace, ready_to_replace, undo_steps},
};

/// Covers QUICKFIND-021: every match that the options allow, from the start of the document wherever the caret is, and the status bar says how many.
#[test]
fn replace_all_when_run_should_replace_every_match_and_say_how_many() {
    let contents = "cart Cart carton\n";
    let cases: [(&[&str], &str, &str); 4] = [
        (&[], "bag bag bagon\n", "3 matches were replaced."),
        (&["matchCase"], "bag Cart bagon\n", "2 matches were replaced."),
        (&["matchWholeWord"], "bag bag carton\n", "2 matches were replaced."),
        (&["matchCase", "matchWholeWord"], "bag Cart carton\n", "1 match was replaced."),
    ];
    for (options, expected, said) in cases {
        // Arrange
        let shell = ready_to_replace(contents, ("cart", "bag")).expect("the box opens");
        for option in options {
            shell.choose(option, "true");
        }
        shell.place_caret(contents.len());

        // Act
        shell.run(REPLACE_ALL, &[]);

        // Assert
        assert_eq!((shell.text().as_str(), shell.status().as_str()), (expected, said), "{options:?}");
        assert!(is_unsaved(&shell), "{options:?}: the document is not saved by itself");
    }
}

/// Covers QUICKFIND-021: what was put in is not searched again, so this ends, and the box then counts what is there.
#[test]
fn replace_all_when_the_new_text_holds_the_old_one_should_replace_each_match_once() {
    // Arrange
    let shell = ready_to_replace("cart cart\n", ("cart", "cart and cart")).expect("the box opens");

    // Act
    shell.run(REPLACE_ALL, &[]);

    // Assert
    assert_eq!(shell.text(), "cart and cart cart and cart\n");
    assert_eq!(shell.numbers().1, json!(4));
}

/// Covers the edge case of an empty new text, as the operator decided: it deletes the matches, and nothing asks first.
#[test]
fn replace_all_when_the_new_text_is_empty_should_delete_the_matches_without_a_question() {
    // Arrange
    let shell = ready_to_replace("cart one, cart two\n", ("cart ", "")).expect("the box opens");

    // Act
    shell.run(REPLACE_ALL, &[]);

    // Assert
    assert_eq!((shell.text().as_str(), shell.status().as_str()), ("one, two\n", "2 matches were replaced."));
    assert!(shell.state("shell.question")["id"].is_null(), "something is asked: {}", shell.state("shell.question"));
}

/// Covers QUICKFIND-021 and UNDOREDO-030: all of it is one step, also with many matches, and Undo brings back the text and where the user was.
#[test]
fn undo_when_everything_was_replaced_should_take_it_back_in_one_step() {
    // Arrange
    let text = "cart one\n".repeat(300);
    let shell = ready_to_replace(&text, ("cart", "bag")).expect("the box opens");
    shell.place_caret(6);
    shell.run(REPLACE_ALL, &[]);
    let (replaced, steps) = (shell.text(), undo_steps(&shell));

    // Act
    shell.run(UNDO, &[]);
    let (taken_back, caret, count) = (shell.text(), shell.selection(), shell.numbers().1);
    shell.run(REDO, &[]);

    // Assert
    assert_eq!((replaced.as_str(), steps), ("bag one\n".repeat(300).as_str(), vec!["Replace All".to_owned()]));
    assert_eq!((taken_back, caret, count), (text, 6..6, json!(300)));
    assert_eq!(shell.text(), replaced);
}

/// Covers QUICKFIND-021: the caret stays at its text, the view at its first line, regions stay as they are, and it is no jump.
#[test]
fn replace_all_when_the_caret_is_in_the_middle_should_leave_it_and_the_view_there() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let text = lines_with(900, "hay cart hay", &[(500, "here cart")]);
    shell.open("Long.txt", &text).expect("the file opens");
    open_to_replace(&shell, ("cart", "shopping bag"));
    let here = places_of("here", &text)[0].clone();
    shell.select(here);
    let (view, places) = (shell.first_visible_line(), shell.place_count());

    // Act
    shell.run(REPLACE_ALL, &[]);

    // Assert
    let replaced = shell.text();
    assert_eq!(replaced.get(shell.selection()), Some("here"), "{:?}", shell.selection());
    assert_eq!((shell.first_visible_line(), shell.place_count()), (view, places));
    assert!(view > 1, "the view is in the middle of the text");
}

/// Covers QUICKFIND-014 and QUICKFIND-021: matches in a collapsed region are replaced without opening it.
#[test]
fn replace_all_when_a_region_is_collapsed_should_replace_in_it_and_leave_it_collapsed() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Block.cs", "hay\nblock\n{\n    cart;\n}\n").expect("the file opens");
    shell.run("editor.toggle-outlining-at-line", &[("line", "2")]);
    open_to_replace(&shell, ("cart", "bag"));

    // Act
    shell.run(REPLACE_ALL, &[]);

    // Assert
    assert_eq!(shell.text(), "hay\nblock\n{\n    bag;\n}\n");
    assert_eq!(shell.editor()["regions"][0]["isCollapsed"], true);
}

/// Covers QUICKFIND-013 and QUICKFIND-021: without a match nothing changes, there is no step, and the status bar says why.
#[test]
fn replace_all_when_nothing_is_found_should_say_so_and_change_nothing() {
    // Arrange
    let shell = ready_to_replace("one\n", ("bicycle", "bag")).expect("the box opens");
    shell.clear_status();

    // Act
    shell.run(REPLACE_ALL, &[]);

    // Assert
    assert_eq!((shell.text().as_str(), is_unsaved(&shell), undo_steps(&shell)), ("one\n", false, Vec::new()));
    assert_eq!(shell.status(), "\"bicycle\" was not found.");
}

/// Covers QUICKFIND-021: only the document of the box is changed, not another one that is open.
#[test]
fn replace_all_when_another_document_is_open_should_leave_that_alone() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let other = shell.open("Other.txt", "cart\n").expect("the file opens");
    shell.open("Shop.txt", "cart\n").expect("the file opens");
    open_to_replace(&shell, ("cart", "bag"));

    // Act
    shell.run(REPLACE_ALL, &[]);

    // Assert
    assert_eq!(shell.text(), "bag\n");
    shell.run("window.activate-document", &[("path", &other)]);
    assert_eq!((shell.text().as_str(), is_unsaved(&shell)), ("cart\n", false));
}

/// Covers QUICKFIND-041: everything works without a window.
#[test]
fn replace_all_when_rustide_has_no_window_should_replace_all_the_same() {
    // Arrange
    let shell = QuickFindShell::headless().expect("the shell can be set up");
    shell.open("Shop.txt", "cart one, cart two\n").expect("the file opens");
    open_to_replace(&shell, ("cart", "bag"));

    // Act
    shell.run(REPLACE_ALL, &[]);

    // Assert
    assert_eq!(shell.text(), "bag one, bag two\n");
}
