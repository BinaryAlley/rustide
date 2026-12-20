//! Integration tests for the number of matches as the box shows it, which is in the state too (QUICKFIND-013, QUICKFIND-035 and AGENTS.md rule 61).

use serde_json::{Value, json};

use crate::quick_find_shell::{CLOSE, FIND_NEXT, QUICK_FIND, QuickFindShell, SET_CHOICE};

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

/// Returns the number that the box shows, or a text that says that the state has none.
fn number_text(shell: &QuickFindShell) -> Value {
    shell.active_box().get("numberText").cloned().unwrap_or_else(|| json!("the state has no numberText"))
}

/// Covers QUICKFIND-013 and QUICKFIND-035: the state has the same words as the box, and null while that shows none.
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
