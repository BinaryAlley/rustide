//! Integration tests for closing the box of Quick Find (QUICKFIND-004): the caret is where it was, as the operator decided on 2026-12-19.

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::quick_find_shell::{CLOSE, FIND_NEXT, FIND_PREVIOUS, QUICK_FIND, QuickFindShell, lines_with, places_of};

/// Covers QUICKFIND-004 and NAVHIST-020: after typing only, caret and selection are as they were, the view is back at the caret, and nothing is a jump, whether
/// the text was found or not.
#[test]
fn close_when_the_user_only_typed_should_leave_caret_selection_and_history_as_they_were() {
    for text_typed in ["needle", "bicycle"] {
        for selected in [4..4, 4..7] {
            // Arrange
            let shell = QuickFindShell::new().expect("the shell can be set up");
            shell.open("Long.txt", &lines_with(600, "hay", &[(400, "needle")])).expect("the file opens");
            shell.select(selected.clone());
            let places_before = shell.place_count();
            shell.find(text_typed);

            // Act
            let outcome = shell.run(CLOSE, &[]);

            // Assert
            assert_eq!(outcome, CommandOutcome::Completed, "{text_typed}");
            assert_eq!(shell.active_box()["isOpen"], false, "{text_typed}");
            assert_eq!(shell.selection(), selected, "{text_typed}");
            assert!(shell.is_line_visible(2), "{text_typed}: the view begins at {}", shell.first_visible_line());
            assert_eq!(shell.place_count(), places_before, "{text_typed}");
        }
    }
}

/// Covers QUICKFIND-004 and QUICKFIND-014: a collapsed region that the view went to stays collapsed.
#[test]
fn close_when_the_match_is_in_a_collapsed_region_should_leave_the_region_collapsed() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Block.cs", "hay\nblock\n{\n    needle;\n}\n").expect("the file opens");
    shell.run("editor.toggle-outlining-at-line", &[("line", "2")]);
    let was_collapsed = shell.editor()["regions"][0]["isCollapsed"].clone();
    shell.find("needle");

    // Act
    shell.run(CLOSE, &[]);

    // Assert
    assert_eq!((was_collapsed, &shell.editor()["regions"][0]["isCollapsed"]), (json!(true), &json!(true)));
}

/// Covers QUICKFIND-004: several carets stay as well.
#[test]
fn close_when_there_are_several_carets_should_leave_them_all() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Carets.txt", "\ncart\n\ncart\n").expect("the file opens");
    shell.run("edit.insert-caret", &[("anchor", "6")]);
    let before = shell.editor()["selections"].clone();
    shell.find("cart");

    // Act
    shell.run(CLOSE, &[]);

    // Assert
    assert_eq!((shell.caret_count(), &shell.editor()["selections"]), (2, &before));
}

/// Covers QUICKFIND-004, inferred there: after Find Next or Find Previous the caret is at the match already, and that stays selected.
#[test]
fn close_when_a_match_was_selected_should_leave_it_selected() {
    for command in [FIND_NEXT, FIND_PREVIOUS] {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        let text = lines_with(600, "hay", &[(400, "needle")]);
        shell.open("Long.txt", &text).expect("the file opens");
        shell.find("needle");
        shell.run(command, &[]);
        let places_before = shell.place_count();

        // Act
        shell.run(CLOSE, &[]);

        // Assert
        assert_eq!(shell.selection(), places_of("needle", &text)[0], "{command}");
        assert!(shell.is_line_visible(400), "{command}: the view begins at {}", shell.first_visible_line());
        assert_eq!(shell.place_count(), places_before, "{command}: closing is no jump");
    }
}

/// Covers QUICKFIND-004: closing one box leaves that of another document open.
#[test]
fn close_when_another_document_has_a_box_should_leave_that_open() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let first = shell.open("First.txt", "cart\n").expect("the file opens");
    shell.run(QUICK_FIND, &[]);
    let second = shell.open("Second.txt", "cart\n").expect("the file opens");
    shell.run(QUICK_FIND, &[]);

    // Act
    shell.run(CLOSE, &[]);

    // Assert
    assert_eq!([&first, &second].map(|path| shell.box_of(path)["isOpen"].clone()), [json!(true), json!(false)]);
}

/// Covers AGENTS.md rule 30: closing what is not open does not look as if something had been done.
#[test]
fn close_when_no_box_is_open_should_refuse() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", "cart\n").expect("the file opens");

    // Act
    let outcome = shell.run(CLOSE, &[]);

    // Assert
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_ne!(shell.active_box(), Value::Null);
}

/// Covers FILECMD-049 for the box: it stays open over a document that is saved to another file, with what it looks for and the matches.
#[test]
fn save_as_when_the_box_is_open_should_keep_it_with_the_document() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let old = shell.open("a.txt", "one two one").expect("the file opens");
    shell.find("one");
    let mut before = shell.box_of(&old);
    let new = shell.folder().join("b.txt").to_string_lossy().into_owned();

    // Act
    shell.run("file.save-as", &[("path", &new)]);
    let after = shell.box_of(&new);
    shell.run(FIND_NEXT, &[]);

    // Assert
    before["path"] = new.as_str().into();
    assert_eq!((&after, before["isOpen"].as_bool()), (&before, Some(true)));
    assert_eq!(shell.box_of(&old), Value::Null);
}
