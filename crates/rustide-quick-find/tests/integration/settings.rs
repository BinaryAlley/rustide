//! Integration tests for what Quick Find keeps and for its settings (QUICKFIND-005, QUICKFIND-040, QUICKFIND-042).

use rustide_user_interface::SettingsRegistry;
use serde_json::{Value, json};

use crate::quick_find_shell::{CLOSE, FIND_NEXT, FIND_PREVIOUS, QUICK_FIND, QuickFindShell};

/// Covers QUICKFIND-005: a text joins the earlier ones when it is used or the box closes, not with every letter.
#[test]
fn set_choice_when_letters_are_typed_should_not_make_each_an_earlier_text() {
    for command in [FIND_NEXT, FIND_PREVIOUS, CLOSE] {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", "cart one\n").expect("the file opens");
        shell.run(QUICK_FIND, &[]);

        // Act
        for typed in ["o", "on", "one"] {
            shell.choose("text", typed);
        }
        let while_typing = shell.earlier_texts();
        shell.run(command, &[]);

        // Assert
        assert_eq!((while_typing, shell.earlier_texts()), (Vec::new(), vec!["one".to_owned()]), "{command}");
    }
}

/// Covers QUICKFIND-005: an empty text is none.
#[test]
fn close_when_the_box_is_empty_should_keep_no_text() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", "cart one\n").expect("the file opens");
    shell.find("");

    // Act
    shell.run(CLOSE, &[]);

    // Assert
    assert_eq!(shell.earlier_texts(), Vec::<String>::new());
}

/// Covers QUICKFIND-005 and QUICKFIND-006: the last text and the options are there after a restart, and no box is open.
#[test]
fn quick_find_when_rustide_was_started_again_should_begin_with_the_text_and_the_options_of_before() {
    // Arrange
    let settings = tempfile::tempdir().expect("a temporary folder can be created");
    let before = QuickFindShell::with_settings(Some(settings.path())).expect("the shell can be set up");
    before.open("Shop.txt", "cart one\n").expect("the file opens");
    before.find("one");
    before.choose("matchCase", "true");
    before.choose("matchWholeWord", "true");
    before.run(FIND_NEXT, &[]);
    before.quit();
    let shell = QuickFindShell::with_settings(Some(settings.path())).expect("the shell can be set up");
    shell.open("Empty.txt", "\n").expect("the file opens");
    let at_first = shell.active_box()["isOpen"].clone();

    // Act
    shell.run(QUICK_FIND, &[]);

    // Assert
    let shown = shell.active_box();
    assert_eq!(at_first, false);
    assert_eq!(
        [&shown["text"], &shown["matchCase"], &shown["matchWholeWord"], &shown["useRegularExpressions"]],
        [&json!("one"), &json!(true), &json!(true), &json!(false)]
    );
}

/// Covers QUICKFIND-040 and QUICKFIND-042: the settings are registered, each with a description.
#[test]
fn settings_when_quick_find_is_registered_should_include_its_own() {
    // Arrange
    let shell = QuickFindShell::new().expect("the shell can be set up");

    // Act
    let settings = shell.context.read(SettingsRegistry::settings);

    // Assert
    for name in ["find.fill-from-editor", "find.show-informational-messages", "find.show-warning-messages"] {
        assert!(settings.iter().any(|(registered, description)| *registered == name && !description.is_empty()), "{name} is not among {settings:?}");
    }
}

/// Covers QUICKFIND-040: the two settings decide about the notes in the status bar, each about its own, and both are on at first.
#[test]
fn find_next_when_a_kind_of_message_is_switched_off_should_leave_the_status_bar_alone() {
    let (informational, warning) = ("find.show-informational-messages", "find.show-warning-messages");
    let cases = [
        (None, true, true),
        (Some((informational, false)), false, true),
        (Some((warning, false)), true, false),
        (Some((informational, true)), true, true),
        (Some((warning, true)), true, true),
    ];
    for (chosen, says_that_it_began_again, says_that_nothing_is_found) in cases {
        // Arrange
        let shell = QuickFindShell::new().expect("the shell can be set up");
        shell.open("Shop.txt", "cart one\n").expect("the file opens");
        if let Some((name, value)) = chosen {
            shell.choose_setting(name, Value::Bool(value));
        }
        let status_after = |text: &str| {
            shell.find(text);
            shell.run(FIND_NEXT, &[]);
            shell.clear_status();
            shell.run(FIND_NEXT, &[]);
            shell.status()
        };

        // Act
        let (found_again, not_found) = (status_after("cart"), status_after("bicycle"));

        // Assert
        assert_eq!(found_again.contains("began again"), says_that_it_began_again, "{chosen:?}: {found_again}");
        assert_eq!(not_found.contains("bicycle"), says_that_nothing_is_found, "{chosen:?}: {not_found}");
    }
}
