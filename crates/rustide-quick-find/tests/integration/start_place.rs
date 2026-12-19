//! Integration tests for the place where a search begins, the caret while the user types, and the first Find Next (QUICKFIND-010, QUICKFIND-011).

use crate::quick_find_shell::{FIND_NEXT, FIND_PREVIOUS, QUICK_FIND, QuickFindShell, lines_with, places_of};

/// Covers QUICKFIND-010: with every letter the view goes to the first match from the place where the box was opened, and back when letters are deleted.
#[test]
fn set_choice_when_letters_are_typed_and_deleted_should_show_the_first_match_from_the_start_place() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let text = lines_with(900, "hay", &[(1, "applicant"), (3, ""), (300, "apple"), (600, "application")]);
    shell.open("Long.txt", &text).expect("the file opens");
    shell.place_caret(places_of("\n\n", &text)[0].end - 1);
    shell.run(QUICK_FIND, &[]);

    for (typed, line) in [("app", 300), ("appl", 300), ("appli", 600), ("applic", 600), ("appl", 300), ("app", 300)] {
        // Act
        shell.choose("text", typed);

        // Assert
        assert!(shell.is_line_visible(line), "{typed}: line {line} is not on the screen, which begins at {}", shell.first_visible_line());
    }
}

/// Covers QUICKFIND-010: typing moves the view, but neither the caret nor the selection.
#[test]
fn set_choice_when_the_text_is_found_should_leave_the_selection_where_it_was() {
    for selected in [0..0, 0..3] {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Long.txt", &lines_with(300, "hay", &[(200, "needle")])).expect("the file opens");
        shell.select(selected.clone());
        shell.run(QUICK_FIND, &[]);

        // Act
        shell.choose("text", "needle");

        // Assert
        assert!(shell.is_line_visible(200), "the view begins at {}", shell.first_visible_line());
        assert_eq!(shell.selection(), selected);
    }
}

/// Covers QUICKFIND-011: right after typing, Find Next selects the match that the view shows, and not the one after it.
#[test]
fn find_next_when_the_text_was_just_typed_should_select_the_match_in_view() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let text = lines_with(900, "hay", &[(2, "needle"), (5, ""), (300, "needle"), (600, "needle")]);
    shell.open("Long.txt", &text).expect("the file opens");
    shell.place_caret(places_of("\n\n", &text)[0].end - 1);
    shell.find("needle");

    // Act
    shell.run(FIND_NEXT, &[]);

    // Assert
    assert_eq!(shell.selection(), places_of("needle", &text)[1]);
}

/// Covers QUICKFIND-011: Find Previous goes to the one before the place where the search began.
#[test]
fn find_previous_when_the_text_was_just_typed_should_select_the_match_before_the_start_place() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let text = lines_with(900, "hay", &[(2, "needle"), (5, ""), (300, "needle"), (600, "needle")]);
    shell.open("Long.txt", &text).expect("the file opens");
    shell.place_caret(places_of("\n\n", &text)[0].end - 1);
    shell.find("needle");

    // Act
    shell.run(FIND_PREVIOUS, &[]);

    // Assert
    assert_eq!(shell.selection(), places_of("needle", &text)[0]);
}

/// Covers QUICKFIND-018: whoever moves the caret in the editor while the box is open makes the new place the start.
#[test]
fn set_choice_when_the_caret_was_moved_meanwhile_should_search_from_the_new_place() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let text = lines_with(900, "hay", &[(300, "apple"), (600, "apple")]);
    shell.open("Long.txt", &text).expect("the file opens");
    shell.find("app");
    shell.place_caret(places_of("apple", &text)[0].end);

    // Act
    shell.choose("text", "appl");

    // Assert
    assert!(shell.is_line_visible(600), "the view begins at {}", shell.first_visible_line());
    shell.run(FIND_NEXT, &[]);
    assert_eq!(shell.selection().start, places_of("apple", &text)[1].start);
}

/// Covers QUICKFIND-019: the main caret is where the search begins. Typing in the box leaves all carets, and Find Next leaves one selection.
#[test]
fn find_next_when_there_are_several_carets_should_go_on_from_the_main_one_alone() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let text = "\ncart\n\ncart\n\ncart\n";
    shell.open("Carets.txt", text).expect("the file opens");
    shell.place_caret(0);
    shell.run("edit.insert-caret", &[("anchor", "12")]);
    shell.run("edit.insert-caret", &[("anchor", "6")]);
    let carets_before = shell.editor()["selections"].clone();

    // Act
    shell.find("cart");
    let carets_while_typing = shell.editor()["selections"].clone();
    shell.run(FIND_NEXT, &[]);

    // Assert
    assert_eq!(carets_before.as_array().map(Vec::len), Some(3));
    assert_eq!(carets_while_typing, carets_before);
    assert_eq!(shell.caret_count(), 1);
    assert_eq!(shell.selection(), places_of("cart", text)[1]);
}

/// Covers QUICKFIND-010: a box that was filled with the word at the caret searches from the start of that word, so the word itself comes first.
#[test]
fn find_next_when_the_box_was_filled_with_the_word_at_the_caret_should_select_that_word() {
    for typed in [None, Some("car")] {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        let text = "one cart\ntwo cart\nthree cart\n";
        shell.open("Shop.txt", text).expect("the file opens");
        let second = places_of("cart", text)[1].clone();
        shell.place_caret(second.start + 2);
        shell.run(QUICK_FIND, &[]);
        if let Some(typed_text) = typed {
            shell.choose("text", typed_text);
        }

        // Act
        shell.run(FIND_NEXT, &[]);

        // Assert
        assert_eq!(shell.selection().start, second.start, "{typed:?}");
    }
}

/// Covers QUICKFIND-010: when there is no match after the start place, the view goes to the first one, without a message and without moving the caret.
#[test]
fn set_choice_when_there_is_no_match_after_the_start_place_should_show_the_first_one() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let text = lines_with(900, "hay", &[(100, "needle"), (200, "needle")]);
    shell.open("Long.txt", &text).expect("the file opens");
    shell.place_caret(text.len());
    shell.run(QUICK_FIND, &[]);
    shell.clear_status();
    let status = shell.status();

    // Act
    shell.choose("text", "needle");

    // Assert
    assert!(shell.is_line_visible(100), "the view begins at {}", shell.first_visible_line());
    assert_eq!((shell.status(), shell.selection()), (status, text.len()..text.len()));
}
