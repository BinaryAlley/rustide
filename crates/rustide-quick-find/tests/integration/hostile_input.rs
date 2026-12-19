//! Hostile-input tests for Quick Find: texts, expressions and arguments that no well-behaved caller produces. Nothing panics, the reason is given, and nothing
//! moves.

use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::quick_find_shell::{FIND_NEXT, QUICK_FIND, QuickFindShell, SET_CHOICE, places_of};

/// Covers QUICKFIND-015: what is wrong with an expression is said in one line, there are no matches, and Find Next goes nowhere.
#[test]
fn set_choice_when_the_expression_is_wrong_should_say_so_and_find_nothing() {
    for expression in ["(", "[a", "a)|(b", r"(a)\1", r"\p{NoSuchClass}", r"(\w{1000}){1000}"] {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", "(cart) [a\n").expect("the file opens");
        shell.find("");
        shell.choose("useRegularExpressions", "true");

        // Act
        shell.choose("text", expression);

        // Assert
        let shown = shell.active_box();
        assert!(shown["error"].as_str().is_some_and(|error| error.lines().count() == 1), "{expression}: {shown}");
        assert!(shown["matchCount"].as_u64().is_none_or(|count| count == 0), "{expression}: {shown}");
        let outcome = shell.run(FIND_NEXT, &[]);
        assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{expression}: {outcome:?}");
        assert_eq!(shell.selection(), 0..0, "{expression}");
        shell.choose("useRegularExpressions", "false");
        assert_eq!(shell.active_box()["error"], Value::Null, "{expression}: as plain text nothing is wrong with it");
    }
}

#[test]
fn set_choice_when_the_text_is_too_long_should_say_so() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Long.txt", "x\n").expect("the file opens");
    shell.run(QUICK_FIND, &[]);

    // Act
    shell.run(SET_CHOICE, &[("choice", "text"), ("value", &"x".repeat(10_001))]);

    // Assert
    let shown = shell.active_box();
    assert!(shown["error"].is_string() || shown["text"].as_str().is_some_and(|text| text.len() <= 10_000), "{}", shown["error"]);
    assert_eq!(shell.selection(), 0..0);
}

#[test]
fn set_choice_when_the_arguments_make_no_sense_should_refuse_and_change_nothing() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", "cart\n").expect("the file opens");
    shell.run(QUICK_FIND, &[]);
    let before = shell.active_box();
    let cases: [&[(&str, &str)]; 6] = [
        &[("choice", "colour"), ("value", "true")],
        &[("choice", "matchCase"), ("value", "perhaps")],
        &[("choice", "place"), ("value", "the-moon")],
        &[("choice", "matchCase")],
        &[("value", "true")],
        &[],
    ];

    for arguments in cases {
        // Act
        let outcome = shell.run(SET_CHOICE, arguments);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "{arguments:?}: {outcome:?}");
        assert_eq!(shell.active_box(), before, "{arguments:?}");
    }
}

/// Covers QUICKFIND-030 and AGENTS.md rule 30: the places that do nothing yet refuse, and the document stays the place.
#[test]
fn set_choice_when_the_place_is_not_implemented_should_refuse_and_keep_the_document() {
    for place in ["all-open-documents", "current-project", "entire-solution"] {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", "cart\n").expect("the file opens");
        shell.run(QUICK_FIND, &[]);

        // Act
        let outcome = shell.run(SET_CHOICE, &[("choice", "place"), ("value", place)]);

        // Assert
        assert!(!matches!(outcome, CommandOutcome::Completed | CommandOutcome::Started { .. }), "{place}: {outcome:?}");
        assert_eq!(shell.active_box()["place"], "current-document", "{place}");
    }
}

#[test]
fn find_next_when_the_options_make_no_sense_should_refuse_and_move_nothing() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", "cart\n").expect("the file opens");

    for arguments in [[("text", "cart"), ("matchCase", "perhaps")], [("text", "("), ("useRegularExpressions", "true")], [("text", ""), ("matchCase", "true")]] {
        // Act
        let outcome = shell.run(FIND_NEXT, &arguments);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "{arguments:?}: {outcome:?}");
        assert_eq!(shell.selection(), 0..0, "{arguments:?}");
    }
}

#[test]
fn find_next_when_the_text_has_unusual_characters_should_select_whole_ones() {
    for (text, searched) in [("a\0b \0", "\0"), ("x𝄞y", "𝄞"), ("ne\u{301} e\u{301}", "e\u{301}"), ("один два", "ДВА")] {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Signs.txt", text).expect("the file opens");
        shell.find(searched);

        // Act
        shell.run(FIND_NEXT, &[]);

        // Assert
        let lowercase = text.to_lowercase();
        let places = places_of(&searched.to_lowercase(), &lowercase);
        assert_eq!((shell.selection(), shell.numbers()), (places[0].clone(), (json!(1), json!(places.len()))), "{searched:?} in {text:?}");
    }
}
