//! Tests of the sweep of the quick actions: requests that are given up, the keyboard while an answer is awaited, applying twice, several carets, comparisons
//! and files with other line endings (specs/editor/quick-actions.md).

use std::{fs, sync::Arc};

use gpui::Focusable;
use rustide_commands::CommandId;
use rustide_language::{ChangedFile, ChangedPlace, ChangedText, QuickActionChanges, QuickActionKind, Utf16Place, fixtures::FakeLanguageService};
use rustide_text::{ComparedSide, TextVersion};
use rustide_user_interface::{CommandDispatcher, LanguageKnowledge};
use serde_json::{Value, json};

use crate::{
    comparison_document::{compare, open_main_window, side},
    editor_fixture::EditorFixture,
    quick_action_menu::{ADDED, actions, active_file, change_at_start, open_document, status_bar, text_of_call},
    quick_actions::{SAMPLE, action, editor_with_actions, select, shell_with_actions, wait},
    text_surface_shell::offsets,
};

/// The command that opens the menu.
const QUICK_ACTIONS: &str = "edit.quick-actions";

/// The command that applies an action.
const APPLY: &str = "edit.apply-quick-action";

/// The text of a file that is not open, with the line ending of Windows.
const SHELF: &str = "class Shelf { }\r\n";

/// The SHA-256 of [`SHELF`].
const HASH_OF_SHELF: &str = "0b59c70aa789a942f550e31d1d162fd394c1e73f917e801a2ad315caf64459d0";

/// What a file in UTF-8 can begin with.
const BYTE_ORDER_MARK: &str = "\u{feff}";

/// Returns whether the menu is open, as automation reads it.
fn is_menu_open(fixture: &EditorFixture) -> bool {
    fixture.state().pointer("/quickActions/isMenuOpen") == Some(&json!(true))
}

/// Applies the action 1 of the list 0 at the caret.
fn apply_first(fixture: &EditorFixture) {
    fixture.run(APPLY, &[("list", "0"), ("action", "1")]);
    fixture.settle();
}

/// Answers the call `call` for changes with [`ADDED`] at the start of the active document.
fn answer_with_change(fixture: &EditorFixture, service: &FakeLanguageService, call: usize) {
    let change = change_at_start(&active_file(fixture), text_of_call(service, call));
    service.answer_quick_action_changes_with(call, Ok(QuickActionChanges::Files(vec![change])));
    fixture.settle();
}

/// Covers QUICKACT-026: Escape cancels the request for the list, as moving the caret and changing the text do. Fails on purpose until it is repaired: Escape
/// only gives the command up, and the host goes on with the request.
#[test]
fn cancel_when_the_menu_is_awaited_should_cancel_the_request() {
    // Arrange
    let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
    service.hold_quick_actions();
    select(&shell.fixture, 4, 4);
    shell.draw();
    shell.window.simulate_keystrokes("ctrl-.");
    shell.draw();
    let last = service.quick_action_calls().len() - 1;
    let was_cancelled = service.is_quick_actions_cancelled(last);

    // Act
    shell.window.simulate_keystrokes("escape");
    shell.draw();

    // Assert
    assert!(!was_cancelled, "the request is under way");
    assert!(service.is_quick_actions_cancelled(last), "the request goes on after Escape");
}

/// Covers QUICKACT-006, which does not say this in so many words: the menu of a late answer does not take the keyboard from where the user has gone on
/// meanwhile. Fails on purpose until it is repaired: what is typed into the other box lands in the code.
#[test]
fn menu_when_the_keyboard_is_elsewhere_by_then_should_not_take_it() {
    // Arrange
    let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
    service.hold_quick_actions();
    select(&shell.fixture, 4, 4);
    shell.draw();
    shell.window.simulate_keystrokes("ctrl-.");
    shell.draw();
    let last = service.quick_action_calls().len() - 1;
    let elsewhere = shell.put_box();
    shell.window.update(|window, app| window.focus(&elsewhere, app));
    shell.draw();
    let was_elsewhere = shell.window.update(|window, _| elsewhere.is_focused(window));

    // Act
    service.answer_quick_actions(last);
    shell.draw();
    shell.window.simulate_keystrokes("x");
    shell.draw();

    // Assert
    assert!(was_elsewhere, "the other box has the keyboard");
    assert_eq!(shell.fixture.text(), SAMPLE, "a key for the other box has changed the code");
}

/// Covers the edge case of QUICKACT-026 "What the language services know can change while the menu is open": the menu stays, and once it has closed the actions
/// are asked for again.
#[test]
fn menu_when_more_was_known_meanwhile_should_be_asked_for_again_once_closed() {
    // Arrange
    let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
    shell.run(QUICK_ACTIONS, &[]);
    shell.fixture.context.update(LanguageKnowledge::mark_changed);
    wait(&shell.fixture, 250);
    shell.draw();
    let while_open = (is_menu_open(&shell.fixture), service.quick_action_calls().len());

    // Act
    shell.window.simulate_keystrokes("escape");
    shell.draw();
    wait(&shell.fixture, 250);
    shell.draw();

    // Assert
    assert_eq!(while_open, (true, 1));
    assert_eq!((is_menu_open(&shell.fixture), service.quick_action_calls().len()), (false, 2));
}

/// Covers QUICKACT-026: an action that is applied twice in a row changes the text once, because the second request cancels the first.
#[test]
fn apply_when_run_twice_quickly_should_change_the_text_once() {
    // Arrange
    let (fixture, service) = editor_with_actions(actions()).expect("the file opens");
    select(&fixture, 3, 3);
    wait(&fixture, 250);

    // Act
    apply_first(&fixture);
    apply_first(&fixture);
    let calls = service.quick_action_changes_calls().len();
    let is_first_cancelled = service.is_quick_action_changes_cancelled(0);
    answer_with_change(&fixture, &service, 0);
    let after_the_first = fixture.text();
    answer_with_change(&fixture, &service, 1);

    // Assert
    assert_eq!((calls, is_first_cancelled), (2, true));
    assert_eq!((after_the_first.as_str(), fixture.text()), (SAMPLE, format!("{ADDED}{SAMPLE}")), "{}", status_bar(&fixture));
}

/// Covers QUICKACT-012: an undo while the changes are awaited stays, and the answer for the text from before changes nothing.
#[test]
fn apply_when_the_text_is_undone_meanwhile_should_not_change_it() {
    // Arrange
    let (fixture, service) = editor_with_actions(actions()).expect("the file opens");
    fixture.run("editor.insert-text", &[("text", "// Typed.\n")]);
    select(&fixture, 13, 13);
    wait(&fixture, 250);

    // Act
    apply_first(&fixture);
    let change = change_at_start(&active_file(&fixture), text_of_call(&service, 0));
    fixture.run("edit.undo", &[]);
    let undone = fixture.text();
    service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(vec![change])));
    fixture.settle();

    // Assert
    assert_eq!(service.quick_action_changes_calls().len(), 1);
    assert_eq!((undone.as_str(), fixture.text().as_str()), (SAMPLE, SAMPLE), "{}", status_bar(&fixture));
}

/// Covers the edge case "Several carets": the actions are those of the main caret.
#[test]
fn quick_actions_when_there_are_several_carets_should_be_for_the_main_one() {
    // Arrange
    let (fixture, service) = editor_with_actions(actions()).expect("the file opens");
    select(&fixture, 3, 3);
    wait(&fixture, 250);

    // Act
    fixture.run("edit.insert-caret", &[("anchor", "15"), ("head", "15")]);
    wait(&fixture, 250);

    // Assert
    let state = fixture.state();
    let main = state.get("primarySelection").and_then(Value::as_u64).and_then(|place| usize::try_from(place).ok()).unwrap_or_default();
    let head = state.pointer(&format!("/selections/{main}/head")).and_then(Value::as_u64).and_then(|place| usize::try_from(place).ok()).unwrap_or_default();
    let asked: Vec<_> = service.quick_action_calls().into_iter().map(|(_, selection)| selection).collect();
    assert_eq!(state.get("selections").and_then(Value::as_array).map(Vec::len), Some(2), "{state}");
    assert_eq!(asked.last(), Some(&offsets(head..head)), "{asked:?}");
}

/// Covers QUICKACT-009: a key that deletes never leaves the menu open over code that it is not for any more.
#[test]
fn menu_when_a_key_that_deletes_is_pressed_should_not_stay_over_changed_code() {
    for key in ["backspace", "delete"] {
        // Arrange
        let (mut shell, _) = shell_with_actions(actions()).expect("the file opens");
        shell.window.simulate_keystrokes("ctrl-.");
        shell.draw();
        let was_open = is_menu_open(&shell.fixture);

        // Act
        shell.window.simulate_keystrokes(key);
        shell.draw();

        // Assert
        let is_changed = shell.fixture.text() != SAMPLE;
        assert!(was_open, "key: {key}");
        assert!(!(is_changed && is_menu_open(&shell.fixture)), "key: {key}, the menu is open over a text that it is not for");
    }
}

/// Covers SPLIT-015 with QUICKACT-026: the menu belongs to the pane with the focus, so it goes with the focus, and an awaited one does not open in the other.
#[test]
fn menu_when_the_focus_goes_to_the_other_pane_should_close_or_not_open() {
    for is_awaited in [false, true] {
        // Arrange
        let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
        shell.run("window.split-editor", &[]);
        select(&shell.fixture, 4, 4);
        wait(&shell.fixture, 250);
        shell.draw();
        if is_awaited {
            service.hold_quick_actions();
            select(&shell.fixture, 5, 5);
        }
        shell.run(QUICK_ACTIONS, &[]);
        let was_open = is_menu_open(&shell.fixture);
        let last = service.quick_action_calls().len() - 1;

        // Act
        shell.run("window.next-split-pane", &[]);
        if is_awaited {
            service.answer_quick_actions(last);
        }
        shell.draw();

        // Assert
        assert_eq!(was_open, !is_awaited);
        assert!(!is_menu_open(&shell.fixture) && shell.window.debug_bounds("menu-0").is_none(), "awaited: {is_awaited}");
    }
}

/// Covers QUICKACT-012 and QUICKACT-020 with COMPARE-048: in the text at the right of a comparison, which can be edited, an action that is offered is applied
/// to it when it is chosen. Where actions cannot be applied, the command is disabled. Fails on purpose until it is repaired: the menu opens, and every action
/// is refused because the file "was closed meanwhile", as the document that the comparison holds has no tab.
#[test]
fn quick_actions_when_a_comparison_has_the_keyboard_should_work_or_be_disabled() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let service = Arc::new(FakeLanguageService::default());
    service.offer_quick_actions(vec![action(1, "Fix it", 0, QuickActionKind::Error)]);
    fixture.classify_csharp_semantically_with(&service);
    let (file, comparison) = compare(&fixture, "\nclass Old\n{\n}\n", "\nclass New\n{\n}\n").expect("the comparison opens");
    let mut window = open_main_window(&mut fixture, &comparison).expect("the window opens");
    fixture.wait_for_structure();
    wait(&fixture, 250);
    let is_enabled = fixture.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(QUICK_ACTIONS)));

    // Act
    window.simulate_keystrokes("ctrl-.");
    window.run_until_parked();
    window.simulate_keystrokes("enter");
    window.run_until_parked();
    let calls = service.quick_action_changes_calls().len();
    if calls > 0 {
        let change = change_at_start(&file, text_of_call(&service, 0));
        service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(vec![change])));
        fixture.settle();
    }

    // Assert
    let text = side(&fixture, &comparison, ComparedSide::Right).map(|(text, _, _)| text);
    let expected = if is_enabled { format!("{ADDED}\nclass New\n{{\n}}\n") } else { "\nclass New\n{\n}\n".to_owned() };
    let has_focus = window.update(|drawn, app| comparison.focus_handle(app).contains_focused(drawn, app));
    assert!(has_focus, "the comparison has the keyboard");
    assert_eq!(text, Ok(expected), "enabled: {is_enabled}, calls: {calls}, status: {}", status_bar(&fixture));
}

/// Covers QUICKACT-012 and QUICKACT-028: a closed file that begins with a byte order mark and has the line endings of Windows is changed unsaved, and saving it
/// changes nothing else in it.
#[test]
fn apply_when_a_closed_file_has_a_byte_order_mark_should_keep_it_and_the_line_endings() {
    // Arrange
    let (fixture, service) = editor_with_actions(actions()).expect("the file opens");
    let shelf = fixture.file("Shelf.cs", format!("{BYTE_ORDER_MARK}{SHELF}")).expect("the file can be written");
    select(&fixture, 3, 3);
    wait(&fixture, 250);
    let added = "// New.\r\n";

    // Act
    apply_first(&fixture);
    let change = ChangedFile {
        path: shelf.clone(),
        text: ChangedText::Closed(HASH_OF_SHELF.to_owned()),
        edits: vec![ChangedPlace { range: Utf16Place::new(0)..Utf16Place::new(0), text: added.to_owned() }],
    };
    service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(vec![change])));
    fixture.settle();
    let (shown, on_disk) = (open_document(&fixture, "Shelf.cs"), fs::read_to_string(&shelf));
    fixture.run("file.save-all", &[]);
    fixture.settle();

    // Assert
    assert_eq!(shown, Some((format!("{added}{SHELF}"), true)), "{}", status_bar(&fixture));
    assert_eq!(on_disk.ok(), Some(format!("{BYTE_ORDER_MARK}{SHELF}")), "nothing is written by applying");
    assert_eq!(fs::read_to_string(&shelf).ok(), Some(format!("{BYTE_ORDER_MARK}{added}{SHELF}")));
}

/// Covers QUICKACT-012 and QUICKACT-028: another open document that was closed and opened again meanwhile, with another text on the disk, has the same version
/// as before. The edits for its earlier text do not get into it, because the action was given up when that document came to the front.
#[test]
fn apply_when_another_document_was_opened_again_with_other_text_should_change_nothing() {
    // Arrange
    let (fixture, service) = editor_with_actions(actions()).expect("the file opens");
    let cart = active_file(&fixture);
    let shelf = fixture.open("Shelf.cs", SHELF).expect("the file opens");
    let version = fixture.version();
    fixture.run("file.open-file", &[("path", &cart.to_string_lossy())]);
    select(&fixture, 3, 3);
    wait(&fixture, 250);
    let list = fixture.state().pointer("/quickActions/list").and_then(Value::as_str).unwrap_or_default().to_owned();
    let path = shelf.to_string_lossy().into_owned();

    // Act
    fixture.run(APPLY, &[("list", &list), ("action", "1")]);
    let calls = service.quick_action_changes_calls().len();
    fixture.run("window.close-document", &[("path", &path)]);
    let was_closed = open_document(&fixture, "Shelf.cs").is_none();
    let other = "struct Rack { }\r\n";
    fixture.open("Shelf.cs", other).expect("the file opens again");
    let version_again = fixture.version();
    fixture.run("file.open-file", &[("path", &cart.to_string_lossy())]);
    let change = ChangedFile {
        path: shelf,
        text: ChangedText::Open(TextVersion::new(version)),
        edits: vec![ChangedPlace { range: Utf16Place::new(6)..Utf16Place::new(11), text: "Board".to_owned() }],
    };
    service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(vec![change])));
    fixture.settle();

    // Assert
    assert_eq!((calls, was_closed), (1, true));
    let shown = open_document(&fixture, "Shelf.cs");
    assert_eq!(shown, Some((other.to_owned(), false)), "versions {version} and {version_again}, {}", status_bar(&fixture));
}
