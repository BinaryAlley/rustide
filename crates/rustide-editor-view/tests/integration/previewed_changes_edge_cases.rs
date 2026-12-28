//! Integration tests for rare cases of the dialog Preview Changes of the quick actions (specs/editor/quick-actions.md, QUICKACT-011): another file while the
//! code has the keyboard, collapsed regions, several carets, several documents and a language host that stops.

use std::fs;

use gpui::VisualTestContext;
use rustide_language::{ChangedPlace, ChangedText, QuickActionChanges, Utf16Place, fixtures::FakeLanguageService};
use rustide_theme::Theme;
use rustide_user_interface::{LanguageHostStops, to_color};
use serde_json::{Value, json};

use crate::{
    previewed_changes::is_dialog_open,
    quick_action_menu::{ADDED, HASH_OF_NOTHING, actions, active_file, change_at_start, open_document, status_bar, text_of_call},
    quick_actions::{SAMPLE, shell_with_actions, wait},
    text_surface_shell::SurfaceShell,
};

/// The command that opens the dialog.
const PREVIEW: &str = "edit.preview-quick-action-changes";

/// The command that selects a row.
const SELECT: &str = "edit.select-previewed-change";

/// The command behind Apply.
const APPLY: &str = "edit.apply-previewed-changes";

/// What the tests choose: the first action of the first list.
const FIRST: &[(&str, &str)] = &[("list", "0"), ("action", "1")];

/// Asks for the dialog and answers with a change at the start of the active file and one behind its field, and with `others`.
fn open_dialog(shell: &mut SurfaceShell, service: &FakeLanguageService, others: Vec<rustide_language::ChangedFile>) {
    shell.fixture.run(PREVIEW, FIRST);
    shell.draw();
    let mut change = change_at_start(&active_file(&shell.fixture), text_of_call(service, 0));
    change.edits.push(ChangedPlace { range: Utf16Place::new(29)..Utf16Place::new(29), text: "    int count;\n".to_owned() });
    service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files([change].into_iter().chain(others).collect())));
    shell.draw();
}

/// Returns the window of the dialog, if it is open.
fn window_of_dialog(shell: &mut SurfaceShell) -> Option<VisualTestContext> {
    let main = shell.window.update(|window, _| window.window_handle());
    let handle = shell.fixture.context.windows().into_iter().find(|handle| *handle != main)?;
    let mut dialog = VisualTestContext::from_window(handle, &shell.fixture.context);
    dialog.update(|window, _| window.activate_window());
    dialog.run_until_parked();
    Some(dialog)
}

/// Returns how many places are marked in the code of `dialog`.
fn marked_count(dialog: &mut VisualTestContext) -> usize {
    dialog.run_until_parked();
    let wanted = to_color(Theme::dark().colors.previewed_change_fill);
    dialog.update(|window, _| window.painted_quads().iter().filter(|quad| quad.background.as_solid() == Some(wanted)).count())
}

/// Covers QUICKACT-011, *Keys*: Esc cancels, Enter applies and Tab goes on from the code, also after a command, such as an agent's, has selected a place in
/// another file while the code had the keyboard. Fails on purpose until it is repaired: the other file gets a new editor, and the keyboard stays with the one
/// that is gone, so that no key does anything any more.
#[test]
fn dialog_when_another_file_is_selected_while_the_code_has_the_keyboard_should_keep_its_keys() {
    // The row 3 is a place in the file that is shown already, and 5 one in the other file.
    for (row, keys) in [("3", "escape"), ("3", "enter"), ("5", "escape"), ("5", "enter"), ("5", "tab tab enter")] {
        // Arrange
        let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
        let other = active_file(&shell.fixture).with_file_name("Shelf.cs");
        fs::write(&other, "").expect("the file can be written");
        open_dialog(&mut shell, &service, vec![change_at_start(&other, ChangedText::Closed(HASH_OF_NOTHING.to_owned()))]);
        let mut dialog = window_of_dialog(&mut shell).expect("the dialog has a window");
        dialog.simulate_keystrokes("tab");

        // Act
        shell.fixture.run(SELECT, &[("row", row)]);
        dialog.run_until_parked();
        dialog.simulate_keystrokes(keys);
        dialog.run_until_parked();
        shell.draw();

        // Assert
        assert!(!is_dialog_open(&shell), "row: {row}, keys: {keys}");
    }
}

/// Covers QUICKACT-011, *Going to a place*: a place in a region that was collapsed in the code is unfolded when its row is selected. Fails on purpose until it
/// is repaired: the keys for outlining go to the code, but the commands refuse it as a text of a comparison, although it has its regions.
#[test]
fn select_previewed_change_when_its_region_is_collapsed_should_unfold_it() {
    // Arrange
    let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
    open_dialog(&mut shell, &service, Vec::new());
    let mut dialog = window_of_dialog(&mut shell).expect("the dialog has a window");
    wait(&shell.fixture, 1_000);
    let at_first = marked_count(&mut dialog);
    dialog.simulate_keystrokes("tab ctrl-m ctrl-l");
    let collapsed = marked_count(&mut dialog);

    // Act
    shell.fixture.run(SELECT, &[("row", "3")]);
    let selected = marked_count(&mut dialog);

    // Assert
    assert_eq!((at_first, collapsed, selected), (2, 1, 2));
}

/// Covers QUICKACT-011 and QUICKACT-012: with several carets and a collapsed region in the document, Apply changes the text in one step, and each caret stays
/// at its place in the code.
#[test]
fn apply_previewed_changes_when_there_are_several_carets_and_a_collapsed_region_should_keep_them() {
    // Arrange
    let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
    shell.fixture.run("edit.insert-caret", &[("anchor", "8"), ("head", "8")]);
    shell.fixture.run("editor.toggle-outlining-at-line", &[("line", "2")]);
    wait(&shell.fixture, 1_000);
    let list = shell.fixture.state().pointer("/quickActions/list").and_then(Value::as_str).unwrap_or_default().to_owned();
    let carets = |shown: &SurfaceShell| -> Vec<u64> {
        let state = shown.fixture.state();
        state.get("selections").and_then(Value::as_array).into_iter().flatten().filter_map(|selection| selection.get("head")?.as_u64()).collect()
    };
    let before = carets(&shell);
    shell.fixture.run(PREVIEW, &[("list", &list), ("action", "1")]);
    shell.draw();
    let change = change_at_start(&active_file(&shell.fixture), text_of_call(&service, 0));
    service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(vec![change])));
    shell.draw();

    // Act
    shell.fixture.run(APPLY, &[]);
    shell.draw();

    // Assert
    let moved: Vec<u64> = before.iter().map(|caret| caret + u64::try_from(ADDED.len()).unwrap_or_default()).collect();
    assert_eq!(shell.fixture.state().pointer("/regions/0/isCollapsed"), Some(&json!(true)));
    assert_eq!(before.len(), 2, "{before:?}");
    assert_eq!(shell.fixture.text(), format!("{ADDED}{SAMPLE}"), "{}", status_bar(&shell.fixture));
    assert_eq!(carets(&shell), moved);
    shell.fixture.run("edit.undo", &[]);
    assert_eq!((shell.fixture.text().as_str(), carets(&shell)), (SAMPLE, before));
}

/// Covers QUICKACT-011, *Apply*, and QUICKACT-012: when another open file has changed while the dialog was open, no file is changed. When none has, all are,
/// unsaved, and one global Undo takes that back.
#[test]
fn apply_previewed_changes_when_several_documents_are_open_should_change_all_or_none() {
    for is_edited in [false, true] {
        // Arrange
        let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
        let cart = active_file(&shell.fixture);
        shell.fixture.open("Shelf.cs", "class Shelf { }\n").expect("the other file opens");
        let other = active_file(&shell.fixture);
        shell.fixture.run("file.open-file", &[("path", &cart.to_string_lossy())]);
        wait(&shell.fixture, 1_000);
        let list = shell.fixture.state().pointer("/quickActions/list").and_then(Value::as_str).unwrap_or_default().to_owned();
        let version = service.opened_documents().into_iter().find(|(path, _)| *path == other).map(|(_, snapshot)| snapshot.version());
        shell.fixture.run(PREVIEW, &[("path", &cart.to_string_lossy()), ("list", &list), ("action", "1")]);
        shell.draw();
        let files = vec![
            change_at_start(&cart, text_of_call(&service, 0)),
            change_at_start(&other, ChangedText::Open(version.expect("the language has the other file"))),
        ];
        service.answer_quick_action_changes_with(0, Ok(QuickActionChanges::Files(files)));
        shell.draw();
        let was_open = is_dialog_open(&shell);
        if is_edited {
            shell.fixture.run("editor.insert-text", &[("text", "y"), ("path", &other.to_string_lossy())]);
        }
        let texts = |shown: &SurfaceShell| ["Cart.cs", "Shelf.cs"].map(|name| open_document(&shown.fixture, name).map_or_default(|(text, _)| text));
        let before = texts(&shell);

        // Act
        shell.fixture.run(APPLY, &[]);
        shell.draw();

        // Assert
        assert!(was_open && !is_dialog_open(&shell), "edited: {is_edited}, {}", status_bar(&shell.fixture));
        if is_edited {
            assert_eq!(texts(&shell), before);
            assert!(status_bar(&shell.fixture).contains("Shelf.cs"), "{}", status_bar(&shell.fixture));
        } else {
            assert_eq!(texts(&shell), before.clone().map(|text| format!("{ADDED}{text}")), "{}", status_bar(&shell.fixture));
            shell.fixture.run("edit.undo-last-global-action", &[]);
            shell.draw();
            assert_eq!(texts(&shell), before);
        }
    }
}

/// Covers QUICKACT-011 with QUICKACT-026: the dialog has what it needs, so it stays when the language host stops, and Apply still changes the text.
#[test]
fn dialog_when_the_language_host_stops_should_stay_and_apply() {
    // Arrange
    let (mut shell, service) = shell_with_actions(actions()).expect("the file opens");
    open_dialog(&mut shell, &service, Vec::new());

    // Act
    shell.fixture.context.update(LanguageHostStops::mark_stopped);
    shell.draw();
    let is_open = is_dialog_open(&shell);
    shell.fixture.run(APPLY, &[]);
    shell.draw();

    // Assert
    assert!(is_open);
    assert!(shell.fixture.text().starts_with(ADDED), "{}", status_bar(&shell.fixture));
    assert_eq!(shell.fixture.state().pointer("/quickActions/isMenuOpen").cloned().unwrap_or(json!(false)), json!(false));
}
