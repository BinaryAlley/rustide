//! Integration tests for the keys of Quick Find in the main window (QUICKFIND-003, QUICKFIND-004, QUICKFIND-008, QUICKFIND-011). Nothing is looked for on the
//! screen: the state, the text and the selection say where the keys went.

use std::sync::Arc;

use rustide_editor_view::{LanguageSupport, register_language};
use rustide_language::{
    LanguageService,
    fixtures::{CompletionItemFixture, FakeLanguageService},
};
use serde_json::{Value, json};

use crate::quick_find_shell::{QuickFindShell, places_of};

/// A text whose first word is at the caret when it is opened.
const SHOP: &str = "cart one\ncart two\ncart three\n";

/// Covers QUICKFIND-001, QUICKFIND-003 and QUICKFIND-010: Ctrl+F moves the focus into the box with its text selected, so typing replaces it and not the
/// document's.
#[test]
fn ctrl_f_when_pressed_in_the_document_should_let_the_user_type_in_the_box() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", SHOP).expect("the file opens");

    // Act
    shell.press("ctrl-f");
    let at_first = shell.active_box()["text"].clone();
    shell.type_text("two");

    // Assert
    let shown = shell.active_box();
    assert_eq!((&at_first, &shown["text"], &shown["matchCount"]), (&json!("cart"), &json!("two"), &json!(1)));
    assert_eq!((shell.text().as_str(), shell.selection()), (SHOP, 0..0));
}

/// Covers QUICKFIND-011: Enter and Shift+Enter in the box, and F3 and Shift+F3 there as well as in the document. The focus stays where it is.
#[test]
fn find_keys_when_pressed_should_go_from_match_to_match_and_leave_the_focus() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.press("ctrl-f");
    let places = places_of("cart", SHOP);

    for (keys, index) in [("enter", 0), ("enter", 1), ("f3", 2), ("shift-enter", 1), ("shift-f3", 0)] {
        // Act
        shell.press(keys);

        // Assert
        assert_eq!(shell.selection(), places[index], "{keys}");
    }
    shell.type_text("three");
    assert_eq!((&shell.active_box()["text"], shell.text().as_str()), (&json!("three"), SHOP), "the focus is in the box");
    shell.press("escape");
    for (keys, searched) in [("f3", "three"), ("shift-f3", "three")] {
        shell.place_caret(0);
        shell.press(keys);
        assert_eq!(shell.selection(), places_of(searched, SHOP)[0], "{keys} in the document");
    }
}

/// Covers QUICKFIND-004: Esc in the box closes it, and the keys go to the document again, at the caret that was there.
#[test]
fn escape_when_pressed_in_the_box_should_close_it_and_go_back_to_the_document() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.place_caret(4);
    shell.press("ctrl-f");
    shell.type_text("two");

    // Act
    shell.press("escape");

    // Assert
    assert_eq!((&shell.active_box()["isOpen"], shell.selection()), (&json!(false), 4..4));
    shell.type_text("s");
    assert_eq!(shell.text(), SHOP.replacen("cart", "carts", 1));
}

/// Covers QUICKFIND-004: in the document each press does one thing: the box, then the other carets, then the selection.
#[test]
fn escape_when_pressed_in_the_document_should_close_the_box_before_anything_else() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.press("ctrl-f");
    shell.focus_document();
    shell.select(0..4);
    shell.run("edit.insert-caret", &[("anchor", "9"), ("head", "13")]);
    let look = |seen_shell: &QuickFindShell| (seen_shell.active_box()["isOpen"].clone(), seen_shell.caret_count(), seen_shell.selection().is_empty());

    // Act
    let mut seen = vec![look(&shell)];
    for _ in 0..3 {
        shell.press("escape");
        seen.push(look(&shell));
    }

    // Assert
    assert_eq!(seen, [(json!(true), 2, false), (json!(false), 2, false), (json!(false), 1, false), (json!(false), 1, true)]);
}

/// Covers QUICKFIND-004: a completion list over the document closes before the box does.
#[test]
fn escape_when_a_completion_list_is_open_should_close_that_first() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    service.offer_completions(CompletionItemFixture::default().create_many(3));
    let registered: Arc<dyn LanguageService> = Arc::<FakeLanguageService>::clone(&service);
    shell.context.update(|app| {
        let language = LanguageSupport {
            can_handle: |path| path.extension().is_some_and(|extension| extension == "cs"),
            structure_provider: None,
            line_comment: None,
            classifier: None,
            language_service: Some(registered),
            indentation_provider: None,
            bracket_pairs: None,
            opening_brace_style: None,
            new_file_contents: None,
        };
        register_language(app, language);
    });
    shell.open("Shop.cs", "class Cart\n{\n    \n}\n").expect("the file opens");
    shell.press("ctrl-f");
    shell.focus_document();
    shell.place_caret(17);
    shell.run("edit.list-members", &[]);
    let look = |seen_shell: &QuickFindShell| (seen_shell.active_box()["isOpen"].clone(), seen_shell.editor()["completionList"] != Value::Null);

    // Act
    let mut seen = vec![look(&shell)];
    for _ in 0..2 {
        shell.press("escape");
        seen.push(look(&shell));
    }

    // Assert
    assert_eq!(seen, [(json!(true), true), (json!(true), false), (json!(false), false)]);
}

/// Covers QUICKFIND-002 and QUICKFIND-008: in the box the keys of the options switch them, on and off.
#[test]
fn option_keys_when_pressed_in_the_box_should_switch_the_options() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.press("ctrl-f");

    for (keys, option) in [("alt-c", "matchCase"), ("alt-w", "matchWholeWord"), ("alt-e", "useRegularExpressions")] {
        for expected in [true, false] {
            // Act
            shell.press(keys);

            // Assert
            let shown = shell.active_box();
            assert_eq!((&shown[option], &shown["text"]), (&json!(expected), &json!("cart")), "{keys}");
        }
    }
    shell.type_text("two");
    let shown = shell.active_box()["text"].clone();
    assert!(shown.as_str().is_some_and(|text| text.ends_with("two")), "the focus left the box: {shown}");
}

/// Covers QUICKFIND-008 and UNDOREDO-012: Ctrl+Z in the box takes back what was typed there, and nothing in the document.
#[test]
fn ctrl_z_when_pressed_in_the_box_should_undo_the_typing_there() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    shell.open("Shop.txt", SHOP).expect("the file opens");
    shell.run("editor.insert-text", &[("text", "my ")]);
    let text = shell.text();
    shell.press("ctrl-f");
    let at_first = shell.active_box()["text"].clone();
    shell.type_text("two");

    // Act
    shell.press("ctrl-z");

    // Assert
    let shown = shell.active_box()["text"].clone();
    assert!(shown != "two" && shown.as_str().is_some_and(|left| "two".starts_with(left) || shown == at_first), "{shown}, after {at_first}");
    assert_eq!(shell.text(), text);
}

/// Covers QUICKFIND-006: a document that comes to the front again has its box, and the keys find there.
#[test]
fn find_keys_when_the_user_comes_back_to_a_document_should_use_its_own_box() {
    // Arrange
    let mut shell = QuickFindShell::new().expect("the shell can be set up");
    let first = shell.open("First.txt", SHOP).expect("the file opens");
    shell.press("ctrl-f");
    shell.type_text("two");
    shell.open("Second.txt", SHOP).expect("the file opens");
    shell.press("ctrl-f");
    shell.type_text("three");
    shell.run("window.activate-document", &[("path", &first)]);

    // Act
    shell.press("f3");

    // Assert
    assert_eq!(shell.selection(), places_of("two", SHOP)[0]);
}
