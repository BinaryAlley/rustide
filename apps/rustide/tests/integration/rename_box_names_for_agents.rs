//! Hostile-input tests for the names that an agent types into the box in which a symbol gets another name (specs/editor/rename.md: RENAME-011, RENAME-013,
//! RENAME-015, RENAME-018, RENAME-023, RENAME-028, RENAME-034 and RENAME-035).

use rustide_language::RenameChanges;
use serde_json::{Value, json};

use crate::{
    mcp_shell::text,
    previewed_changes_shell::{is_refused, is_refused_to_a_person},
    quick_action_shell::{ActionShell, has_failed_with_a_reason},
    rename_shell::{APPLY, BOX, CLOSED_FILES, RENAME, RenameBox as _, Renames as _, SET_NAME, start_renaming},
};

/// The most code units that a name may have, and that are drawn of a longer text.
const LONGEST_NAME: usize = 512;

/// The longest message that is still one to read, however long the name is.
const LONGEST_MESSAGE: usize = 2_000;

/// Opens the box as the agent, or as a person, with its places known and nothing typed.
///
/// # Panics
///
/// Panics when the app does not start, which makes the test fail.
#[expect(clippy::expect_used, reason = "an app that does not start must fail the test that needs it")]
fn with_open_box(is_by_the_agent: bool) -> ActionShell {
    let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
    shell.open_box(is_by_the_agent);
    shell.find_places_in(&[shell.shelf_change()]);
    shell
}

/// Covers RENAME-013, RENAME-028 and RENAME-035: what is surely no name is never asked about, the Enter of the agent fails in few words, nothing changes, and
/// the box stays.
#[test]
fn apply_rename_when_the_text_is_surely_no_name_should_ask_nothing_and_change_nothing() {
    let cases = [
        ("a digit first", "1a".to_owned()),
        ("white space in it", "a b".to_owned()),
        ("a tab in it", "a\tb".to_owned()),
        ("code", "Hamper { } class Other".to_owned()),
        ("a path", "..\\..\\Hamper".to_owned()),
    ];
    for is_opened_by_the_agent in [true, false] {
        for (case, name) in &cases {
            // Arrange
            let shell = with_open_box(is_opened_by_the_agent);
            let before = shell.now();
            shell.run_for(true, SET_NAME, &[("name", name)]);

            // Act
            let outcome = shell.run_for(true, APPLY, &[]);

            // Assert
            let ending = shell.ending(outcome.as_ref());
            assert!(has_failed_with_a_reason(&ending) && text(&ending, "message").len() < LONGEST_MESSAGE, "{case}: {:.300}", ending.to_string());
            assert_eq!(shell.service.rename_calls().len(), 0, "{case}");
            assert_eq!(shell.now(), before, "{case}");
            assert_eq!(shell.open_rename().get("isValid"), Some(&json!(false)), "{case}: the box stays");
        }
    }
}

/// Covers RENAME-011, RENAME-028 and RENAME-035: a text longer than a name may be is refused in few words, when it is typed or at Enter. It is never asked
/// about, at most the first 512 code units are drawn, and nothing changes.
#[test]
fn set_new_name_when_the_text_is_too_long_should_refuse_it_in_few_words() {
    for name in ["a".repeat(LONGEST_NAME + 1), "\u{20000}".repeat(LONGEST_NAME / 2 + 1), "a".repeat(1_000_000)] {
        // Arrange
        let shell = with_open_box(true);
        let before = shell.now();

        // Act
        let typed = shell.run_for(true, SET_NAME, &[("name", &name)]);

        // Assert
        let drawn_count = text(&shell.read(BOX), "drawnName").encode_utf16().count();
        let ending = shell.ending(if is_refused(typed.as_ref()) { typed } else { shell.run_for(true, APPLY, &[]) }.as_ref());
        let case = format!("{} bytes", name.len());
        assert!(has_failed_with_a_reason(&ending) && text(&ending, "message").len() < LONGEST_MESSAGE, "{case}: {:.300}", ending.to_string());
        assert!(drawn_count <= LONGEST_NAME, "{case}: {drawn_count} units are drawn");
        assert_eq!((shell.service.rename_calls().len(), shell.now()), (0, before), "{case}");
        assert!(!shell.open_rename().is_null(), "{case}: the box stays");
    }
}

/// Covers RENAME-028, RENAME-029 and RENAME-035: a name with line breaks, or with characters that cannot be seen or turn the text around, is given only when
/// the language service takes it. No name with a control character is ever asked about, and nothing changes when the answer is that it is none.
#[test]
fn apply_rename_when_the_name_has_characters_that_hide_should_leave_the_last_word_to_the_language() {
    let names = [
        "Ham\nper",
        "Ham\r\nper",
        "Ham\rper",
        "Ham\0per",
        "Ham\u{1b}per",
        "Ham\u{85}per",
        "Ham\u{2028}per",
        "Ham\u{202e}per",
        "\u{2066}Hamper\u{2069}",
        "Ham\u{200b}per",
        "Ham\u{feff}per",
    ];
    for name in names {
        // Arrange
        let shell = with_open_box(true);
        let before = shell.now();
        shell.run_for(true, SET_NAME, &[("name", name)]);

        // Act
        let outcome = shell.run_for(true, APPLY, &[]);
        if !shell.service.rename_calls().is_empty() {
            shell.answer_rename(RenameChanges::InvalidName);
        }

        // Assert
        let ending = shell.ending(outcome.as_ref());
        let asked: Vec<String> = shell.service.rename_calls().into_iter().map(|(.., asked)| asked).collect();
        assert!(has_failed_with_a_reason(&ending), "{name:?}: {ending}");
        assert!(!asked.iter().any(|own| own.chars().any(|character| character.is_ascii_control())), "{name:?}: {asked:?}");
        assert_eq!(shell.now(), before, "{name:?}");
    }
}

/// Covers RENAME-023, "What is surely no name (RENAME-035) is refused at once, and an open rename stays": the language service is asked nothing, nothing
/// changes, and the box of a person stays with its name and the keyboard, whoever tried it.
#[test]
fn rename_when_the_new_name_is_surely_none_should_be_refused_and_leave_the_open_box() {
    let cases = [
        ("a digit first", "1a".to_owned()),
        ("white space in it", "a b".to_owned()),
        ("a sign in it", "a-b".to_owned()),
        ("one code unit too long", "a".repeat(LONGEST_NAME + 1)),
        ("too long in code units, not in characters", "\u{20000}".repeat(LONGEST_NAME / 2 + 1)),
        ("empty", String::new()),
        ("the sign before a name alone", "@".to_owned()),
        ("two signs before the name", "@@a".to_owned()),
    ];
    for is_by_the_agent in [true, false] {
        for (case, name) in &cases {
            // Arrange
            let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
            shell.open_answered_box(false, &[shell.shelf_change()], Vec::new()).expect("the box opens");
            let calls = || (shell.service.rename_places_calls().len(), shell.service.rename_calls().len());
            let (before, names, calls_before, path) = (shell.now(), shell.names_in_box(), calls(), shell.cart().to_string_lossy().into_owned());
            let arguments = [("path", path.as_str()), ("newName", name.as_str())];

            // Act
            let is_refused_at_once = if is_by_the_agent {
                is_refused(shell.shell.run_as(&shell.agent, RENAME, &arguments).as_ref())
            } else {
                is_refused_to_a_person(&shell.shell.run_only(RENAME, &arguments))
            };
            shell.shell.settle();

            // Assert
            let told = format!("{case}, by the agent: {is_by_the_agent}");
            assert!(is_refused_at_once, "{told}");
            assert_eq!((shell.now(), shell.names_in_box(), calls()), (before, names, calls_before), "{told}");
            shell.press("end s");
            assert_eq!(shell.names_in_box()[1], json!("Hampers"), "{told}: the keyboard is in the field");
        }
    }
}

/// Covers RENAME-018 and RENAME-023, "starting another rename gives up the one before": a new name that can be one gives up the box of a person, the longest
/// one too.
#[test]
fn rename_when_the_new_name_can_be_one_should_give_up_the_open_box() {
    for is_by_the_agent in [true, false] {
        for name in ["Crate".to_owned(), "@Crate".to_owned(), "a".repeat(LONGEST_NAME)] {
            // Arrange
            let shell = start_renaming(&[CLOSED_FILES]).expect("the app starts");
            shell.open_answered_box(false, &[shell.shelf_change()], Vec::new()).expect("the box opens");
            let (before, calls) = (shell.now(), shell.service.rename_places_calls().len());

            // Act
            let outcome = shell.run_for(is_by_the_agent, RENAME, &[("path", &shell.cart().to_string_lossy()), ("newName", &name)]);

            // Assert
            let case = format!("{} characters, by the agent: {is_by_the_agent}: {outcome:?}", name.len());
            assert_ne!(shell.names_in_box()[1], json!("Hamper"), "{case}");
            assert!(shell.service.rename_places_calls().len() > calls, "{case}: the places are asked for");
            assert_eq!(shell.now(), before, "{case}: nothing changes before the answer");
        }
    }
}

/// Covers RENAME-015 and RENAME-019: with an empty name, white space alone or the old name, the Enter of the agent asks nothing and changes nothing.
#[test]
fn apply_rename_when_there_is_nothing_to_give_should_change_nothing() {
    for name in ["", " ", " \t ", "Cart", " Cart "] {
        // Arrange
        let shell = with_open_box(true);
        let before = shell.now();
        shell.run_for(true, SET_NAME, &[("name", name)]);

        // Act
        let outcome = shell.apply_box(true);

        // Assert
        assert_eq!((shell.now(), shell.service.rename_calls().len()), (before, 0), "{name:?}: {outcome:?}");
        assert_eq!(shell.open_rename(), Value::Null, "{name:?}: the box closes, as at Esc: {outcome:?}");
    }
}
