//! Integration tests for Replace Next in the box (QUICKFIND-020).

use std::ops::Range;

use rustide_commands::CommandOutcome;
use serde_json::json;

use crate::{
    quick_find_shell::{CLOSE, FIND_NEXT, QuickFindShell, lines_with, places_of},
    replace_shell::{REDO, REPLACE_ALL, REPLACE_NEXT, UNDO, is_unsaved, open_to_replace, ready_to_replace, undo_steps},
};

/// A document where the selection is no match: what that shows, its text, the selected bytes, the text to find, and the option that is on, if one is.
type WithoutMatch = (&'static str, &'static str, Range<usize>, &'static str, Option<&'static str>);

/// Covers QUICKFIND-020: the first press only selects, each further one replaces and goes on, and nothing is saved.
#[test]
fn replace_next_when_repeated_should_replace_one_match_after_the_other() {
    // Arrange
    let shell = ready_to_replace("cart one, cart two\n", ("cart", "bag")).expect("the box opens");

    // Act
    let mut seen = Vec::new();
    for _ in 0..3 {
        shell.run(REPLACE_NEXT, &[]);
        seen.push((shell.text(), shell.selection(), shell.numbers()));
    }

    // Assert
    let expected = [
        ("cart one, cart two\n", 0..4, (json!(1), json!(2))),
        ("bag one, cart two\n", 9..13, (json!(1), json!(1))),
        ("bag one, bag two\n", 12..12, (json!(null), json!(0))),
    ];
    assert_eq!(seen, expected.map(|(text, selected, numbers)| (text.to_owned(), selected, numbers)));
    assert!(is_unsaved(&shell));
}

/// Covers QUICKFIND-020: what is selected is replaced only if it is a match of this search, as a whole and where it stands. Otherwise no text changes.
#[test]
fn replace_next_when_the_selection_is_no_match_should_only_select_the_next_one() {
    let cases: [WithoutMatch; 7] = [
        ("only a caret", "Total Total\n", 2..2, "Total", None),
        ("another text", "Price Total\n", 0..5, "Total", None),
        ("a part of a match", "Total Total\n", 0..3, "Total", None),
        ("other capitals", "total Total\n", 0..5, "Total", Some("matchCase")),
        ("a part of a longer word", "Totals Total\n", 0..5, "Total", Some("matchWholeWord")),
        ("a text that is a match only by itself", "xTotal Total\n", 1..6, r"^Total|\bTotal", Some("useRegularExpressions")),
        ("two matches at once", "TotalTotal Total\n", 0..10, "Total", None),
    ];
    for (case, contents, selected, text, option) in cases {
        // Arrange
        let shell = ready_to_replace(contents, (text, "Sum")).expect("the box opens");
        if let Some(option) = option {
            shell.choose(option, "true");
        }
        shell.select(selected);

        // Act
        shell.run(REPLACE_NEXT, &[]);

        // Assert
        assert_eq!((shell.text().as_str(), is_unsaved(&shell)), (contents, false), "{case}");
        assert_eq!(contents.get(shell.selection()), Some("Total"), "{case}");
    }
}

/// Covers QUICKFIND-020: a match that was selected before the box opened, by Find Next or by hand, is replaced at once.
#[test]
fn replace_next_when_a_match_is_selected_should_replace_it() {
    for selects_by_hand in [true, false] {
        // Arrange
        let text = "cart one\ncart two\ncart three\n";
        let shell = ready_to_replace(text, ("cart", "bag")).expect("the box opens");
        if selects_by_hand {
            shell.select(0..4);
        } else {
            shell.run(FIND_NEXT, &[]);
        }

        // Act
        shell.run(REPLACE_NEXT, &[]);

        // Assert
        assert_eq!(shell.text(), "bag one\ncart two\ncart three\n", "{selects_by_hand}");
        assert_eq!(shell.selection(), 8..12, "{selects_by_hand}");
    }
}

/// Covers QUICKFIND-020 and QUICKFIND-021: the text that was put in is not searched again, so the next match is the one behind it.
#[test]
fn replace_next_when_the_new_text_holds_the_old_one_should_go_on_behind_it() {
    // Arrange
    let shell = ready_to_replace("cart cart\n", ("cart", "cart cart cart")).expect("the box opens");
    shell.select(0..4);

    // Act
    shell.run(REPLACE_NEXT, &[]);

    // Assert
    assert_eq!(shell.text(), "cart cart cart cart\n");
    assert_eq!(shell.selection(), 15..19);
}

/// Covers QUICKFIND-011 and QUICKFIND-020: after the last match it goes on at the start of the document, and says so.
#[test]
fn replace_next_when_the_last_match_is_replaced_should_go_on_at_the_start() {
    // Arrange
    let text = "cart one\ncart two\n";
    let shell = ready_to_replace(text, ("cart", "bag")).expect("the box opens");
    shell.select(places_of("cart", text)[1].clone());
    shell.clear_status();

    // Act
    shell.run(REPLACE_NEXT, &[]);

    // Assert
    assert_eq!((shell.text().as_str(), shell.selection()), ("cart one\nbag two\n", 0..4));
    assert!(shell.status().contains("began again at the start"), "{}", shell.status());
}

/// Covers QUICKFIND-020: after the only match the caret stands behind the new text, and nobody reads that the text was not found, since it was.
#[test]
fn replace_next_when_the_only_match_is_replaced_should_leave_the_caret_behind_the_new_text() {
    // Arrange
    let shell = ready_to_replace("one cart two\n", ("cart", "bag")).expect("the box opens");
    shell.select(4..8);

    // Act
    shell.run(REPLACE_NEXT, &[]);

    // Assert
    assert_eq!((shell.text().as_str(), shell.selection()), ("one bag two\n", 7..7));
    assert!(!shell.status().contains("was not found"), "{}", shell.status());
}

/// Covers QUICKFIND-013 and QUICKFIND-020: without any match nothing changes, and the status bar says it as after Find Next.
#[test]
fn replace_next_when_nothing_is_found_should_say_so_and_change_nothing() {
    // Arrange
    let shell = ready_to_replace("one\n", ("bicycle", "bag")).expect("the box opens");
    shell.select(0..3);
    shell.clear_status();

    // Act
    shell.run(REPLACE_NEXT, &[]);

    // Assert
    assert_eq!((shell.text().as_str(), shell.selection(), is_unsaved(&shell)), ("one\n", 0..3, false));
    assert_eq!(shell.status(), "\"bicycle\" was not found.");
}

/// Covers QUICKFIND-011 and QUICKFIND-020: the next match is scrolled into view, and a region that hides it opens.
#[test]
fn replace_next_when_the_next_match_is_out_of_view_should_show_it() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    let text = lines_with(900, "hay", &[(1, "needle"), (600, "needle")]);
    shell.open("Long.txt", &text).expect("the file opens");
    open_to_replace(&shell, ("needle", "pin"));
    shell.select(0..6);

    // Act
    shell.run(REPLACE_NEXT, &[]);

    // Assert
    assert!(shell.is_line_visible(600), "the view begins at {}", shell.first_visible_line());
    assert!(shell.text().starts_with("pin\nhay\n"));
}

/// Covers QUICKFIND-020, UNDOREDO-030 and UNDOREDO-031: each press that replaces is one step, which Undo takes back with the match, and Redo makes again.
#[test]
fn undo_when_matches_were_replaced_one_by_one_should_take_them_back_one_by_one() {
    // Arrange
    let shell = ready_to_replace("cart one, cart two\n", ("cart", "bag")).expect("the box opens");
    for _ in 0..3 {
        shell.run(REPLACE_NEXT, &[]);
    }
    let steps = undo_steps(&shell);

    // Act
    let texts = [UNDO, UNDO, REDO].map(|command| {
        shell.run(command, &[]);
        shell.text()
    });

    // Assert
    assert_eq!(steps, ["Replace Next", "Replace Next"]);
    assert_eq!(texts, ["bag one, cart two\n", "cart one, cart two\n", "bag one, cart two\n"]);
    assert_eq!(shell.numbers().1, json!(1), "the box counts again");
}

/// Covers QUICKFIND-023: nobody replaces with a text that is not on the screen, so both commands need the box with that row.
#[test]
fn replace_next_when_no_row_for_the_new_text_is_open_should_refuse() {
    for command in [REPLACE_NEXT, REPLACE_ALL] {
        for closes_the_box in [true, false] {
            // Arrange
            let shell = ready_to_replace("cart cart\n", ("cart", "bag")).expect("the box opens");
            shell.select(0..4);
            if closes_the_box {
                shell.run(CLOSE, &[]);
            } else {
                shell.choose("isReplaceShown", "false");
            }

            // Act
            let outcome = shell.run(command, &[]);

            // Assert
            let refusal = if let CommandOutcome::Failed { message } = &outcome { message.as_str() } else { "" };
            assert!(!refusal.is_empty(), "{command}, {closes_the_box}: {outcome:?}");
            assert_eq!(shell.text(), "cart cart\n", "{command}, {closes_the_box}");
        }
    }
}
