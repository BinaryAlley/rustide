//! Integration tests for the number of matches as the status bar shows it, which is in the state of the box too (QUICKFIND-013, QUICKFIND-035 and AGENTS.md
//! rule 61).

use rustide_commands::CommandOutcome;
use rustide_user_interface::StatusMessage;
use serde_json::{Value, json};

use crate::{
    find_box::{TEXT, bounds_of, click},
    quick_find_shell::{CLOSE, FIND_NEXT, QUICK_FIND, QuickFindShell, SET_CHOICE},
};

/// The part of the search text in which the user types.
const TEXT_FIELD: &str = "quick-find-text-field";

/// Returns a shell whose box is open and empty over a document with three carts, one of them with a capital.
///
/// # Errors
///
/// Returns why the shell could not be set up.
fn opened() -> Result<QuickFindShell, String> {
    let shell = QuickFindShell::new()?;
    shell.open("Shop.txt", "\ncart one\nCart two\ncart three\n")?;
    shell.run(QUICK_FIND, &[]);
    Ok(shell)
}

/// Returns the number of the box, or a text that says that the state has none.
fn number_text(shell: &QuickFindShell) -> Value {
    shell.active_box().get("numberText").cloned().unwrap_or_else(|| json!("the state has no numberText"))
}

/// Covers QUICKFIND-013 and QUICKFIND-035: the state says it in words, and has null while there is nothing to count.
#[test]
fn number_text_when_the_text_changes_should_say_how_many_matches_there_are() {
    // Arrange
    let shell = opened().expect("the box opens");
    let when_empty = number_text(&shell);

    for (choice, value, expected) in [
        ("text", "cart", json!("3 matches")),
        ("matchCase", "true", json!("2 matches")),
        ("text", "two", json!("1 match")),
        ("text", "bicycle", json!("No matches")),
        ("text", "", Value::Null),
        ("useRegularExpressions", "true", Value::Null),
        ("text", "(", Value::Null),
        ("text", "c.rt", json!("2 matches")),
    ] {
        // Act
        shell.choose(choice, value);

        // Assert
        assert_eq!(number_text(&shell), expected, "{choice} {value}");
    }
    assert_eq!(when_empty, Value::Null);
}

/// Covers QUICKFIND-013: with a selected match the number says which one it is, and without a box there is none.
#[test]
fn number_text_when_a_match_is_selected_should_say_which_one() {
    // Arrange
    let shell = opened().expect("the box opens");
    shell.choose("text", "cart");

    for expected in ["1 of 3", "2 of 3", "3 of 3", "1 of 3"] {
        // Act
        shell.run(FIND_NEXT, &[]);

        // Assert
        assert_eq!(number_text(&shell), expected);
    }
    shell.run(CLOSE, &[]);
    assert_eq!(number_text(&shell), Value::Null);
}

/// Covers QUICKFIND-013: until the whole text has been searched the number is "...".
#[test]
fn number_text_when_the_matches_are_counted_should_say_that_it_goes_on() {
    // Arrange
    let shell = opened().expect("the box opens");

    // Act
    shell.start(SET_CHOICE, &[("choice", "text"), ("value", "cart")]);
    let while_counting = (shell.active_box()["matchCount"].clone(), number_text(&shell));
    shell.settle();

    // Assert
    assert_eq!(while_counting, (Value::Null, json!("...")));
    assert_eq!(number_text(&shell), "3 matches");
}

/// Returns the number that stands in the status bar, or null.
fn number_in_status_bar(shell: &QuickFindShell) -> Value {
    shell.state("shell.status-bar").get("standingText").cloned().unwrap_or_default()
}

/// Covers QUICKFIND-013: the status bar has the same words as the state, and none while there is nothing to count.
#[test]
fn status_bar_when_the_text_changes_should_say_how_many_matches_there_are() {
    // Arrange
    let mut shell = opened().expect("the box opens");
    let field = bounds_of(&mut shell, TEXT_FIELD);

    for (text, expected) in [("cart", json!("3 matches")), ("bicycle", json!("No matches")), ("two", json!("1 match")), ("", Value::Null)] {
        // Act
        shell.start(SET_CHOICE, &[("choice", "text"), ("value", text)]);
        let while_counting = number_in_status_bar(&shell);
        shell.settle();

        // Assert
        assert_eq!(while_counting, if text.is_empty() { Value::Null } else { json!("...") }, "{text}");
        assert_eq!((number_in_status_bar(&shell), number_text(&shell)), (expected.clone(), expected), "{text}");
        assert_eq!(bounds_of(&mut shell, TEXT_FIELD), field, "{text}: the search text has all the room");
    }
}

/// Covers QUICKFIND-013: the number goes when the box closes, also with its document.
#[test]
fn status_bar_when_the_box_closes_should_have_no_number() {
    for close in [CLOSE, "window.close-document"] {
        // Arrange
        let shell = opened().expect("the box opens");
        shell.choose("text", "cart");
        let before = number_in_status_bar(&shell);

        // Act
        let closed = shell.run(close, &[]);

        // Assert
        assert_eq!(closed, CommandOutcome::Completed, "{close}");
        assert_eq!((before, number_in_status_bar(&shell)), (json!("3 matches"), Value::Null), "{close}");
    }
}

/// Covers QUICKFIND-013: of several boxes the number is that of the document in front, until its box closes.
#[test]
fn status_bar_when_several_boxes_are_open_should_follow_the_document_in_front() {
    // Arrange
    let mut shell = opened().expect("the box opens");
    let first = shell.active_box()["path"].as_str().unwrap_or_default().to_owned();
    shell.choose("text", "cart");
    shell.open("Other.txt", "cart\n").expect("the file opens");
    let after_opening = number_in_status_bar(&shell);
    shell.run(QUICK_FIND, &[]);
    shell.choose("text", "cart");
    let in_the_second = number_in_status_bar(&shell);

    // Act
    shell.run("window.activate-document", &[("path", &first)]);
    let after_going_back = number_in_status_bar(&shell);
    click(&mut shell, TEXT);
    let with_the_focus = number_in_status_bar(&shell);
    shell.run(CLOSE, &[]);

    // Assert
    assert_eq!([after_opening, in_the_second, after_going_back], [Value::Null, json!("1 match"), json!("3 matches")]);
    assert_eq!((with_the_focus, number_in_status_bar(&shell)), (json!("3 matches"), Value::Null));
}

/// Covers QUICKFIND-013: what a step says stands behind the number, and goes with the next step, which has nothing to do with it.
#[test]
fn status_bar_when_a_step_has_a_message_should_have_it_behind_the_number_until_the_next_step() {
    // Arrange
    let shell = opened().expect("the box opens");
    shell.choose("text", "cart");
    shell.clear_status();
    let mut shown = Vec::new();

    // Act
    for _ in 0..5 {
        shell.run(FIND_NEXT, &[]);
        shown.push((number_in_status_bar(&shell), shell.status() == StatusMessage::READY));
    }
    shell.choose("text", "bicycle");
    shell.run(FIND_NEXT, &[]);
    let after_a_step = shell.status();
    shell.choose("text", "cart");

    // Assert
    let expected = [("1 of 3", true), ("2 of 3", true), ("3 of 3", true), ("1 of 3", false), ("2 of 3", true)];
    assert_eq!(shown, expected.map(|(number, is_ready)| (json!(number), is_ready)));
    assert!(after_a_step.contains("bicycle"), "{after_a_step}");
    assert_eq!(shell.status(), StatusMessage::READY);
}

/// Covers QUICKFIND-044: what an agent looks for does not change the number of the user.
#[test]
fn status_bar_when_an_agent_searches_should_keep_the_number_of_the_user() {
    // Arrange
    let shell = opened().expect("the box opens");
    shell.choose("text", "cart");

    // Act
    shell.run_as_an_agent(FIND_NEXT, &[("text", "1")]);

    // Assert
    assert_eq!(number_in_status_bar(&shell), "3 matches");
}

/// Covers QUICKFIND-013: the number is that of the document in front. While that has no open box there is none, and back in the other one its number is there
/// again.
#[test]
fn status_bar_when_another_document_is_in_front_should_have_only_its_number() {
    // Arrange
    let shell = opened().expect("the box opens");
    let first = shell.active_box()["path"].as_str().unwrap_or_default().to_owned();
    shell.choose("text", "cart");

    // Act
    let second = shell.open("Other.txt", "cart\n").expect("the file opens");
    let without_a_box = number_in_status_bar(&shell);
    shell.run(QUICK_FIND, &[]);
    shell.choose("text", "cart");
    let with_a_box = number_in_status_bar(&shell);
    shell.run("window.activate-document", &[("path", &first)]);
    let back_in_the_first = number_in_status_bar(&shell);
    shell.run("window.activate-document", &[("path", &second)]);
    shell.run(CLOSE, &[]);

    // Assert
    assert_eq!([without_a_box, with_a_box, back_in_the_first], [Value::Null, json!("1 match"), json!("3 matches")]);
    assert_eq!(number_in_status_bar(&shell), Value::Null, "after closing the box in front");
}
