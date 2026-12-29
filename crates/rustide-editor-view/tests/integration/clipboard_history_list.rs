//! Integration tests for the list of the clipboard history (specs/shell/menu-bar.md, MENUBAR-057 and MENUBAR-060 to MENUBAR-064).

use std::collections::BTreeSet;

use gpui::{ClipboardItem, Modifiers, px};
use rustide_commands::{CommandOrigin, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, READ_THE_CLIPBOARD, StateRegistry, copy_to_clipboard};
use serde_json::{Value, json};

use crate::{editor_fixture::EditorFixture, text_surface_shell::SurfaceShell};

/// The command that opens the list.
const SHOW: &str = "edit.show-clipboard-history";

/// The command that pastes a text of the history.
const PASTE: &str = "edit.paste-from-clipboard-history";

/// The command that closes the list.
const CLOSE: &str = "edit.close-clipboard-history";

/// The debug selector of the second row of the list.
const SECOND_ROW: &str = "menu-0-row-1";

/// Something that closes the list.
type Closing<'case> = &'case dyn Fn(&EditorFixture);

/// Copies `texts` in Rustide, one after the other.
fn copy(fixture: &EditorFixture, texts: &[&str]) {
    fixture.context.read(|app| {
        for text in texts {
            copy_to_clipboard(ClipboardItem::new_string((*text).to_owned()), app);
        }
    });
}

/// Returns the state of the history as a person reads it.
fn history(fixture: &EditorFixture) -> Value {
    fixture.context.read(|app| StateRegistry::read(app, "edit.clipboard-history")).unwrap_or_default()
}

/// Returns the text that is selected in the open list, or `None` while none is open.
fn selected_text(fixture: &EditorFixture) -> Option<String> {
    let state = history(fixture);
    let selected = state.get("selected").filter(|number| !number.is_null())?;
    let entry = state.get("entries")?.as_array()?.iter().find(|entry| entry.get("entry") == Some(selected))?;
    entry.get("text")?.as_str().map(str::to_owned)
}

/// Returns the number of the recorded text `text`, as the command takes it.
fn number_of(fixture: &EditorFixture, text: &str) -> String {
    let state = history(fixture);
    let entries = state.get("entries").and_then(Value::as_array).cloned().unwrap_or_default();
    entries.iter().find(|entry| entry.get("text") == Some(&json!(text))).and_then(|entry| entry.get("entry")).map_or_default(Value::to_string)
}

/// Returns a window with the file `Notes.txt` that holds `text`, after `texts` were copied in Rustide.
///
/// # Errors
///
/// Returns why the document could not be opened.
fn shell_with(text: &str, texts: &[&str]) -> Result<SurfaceShell, String> {
    let shell = SurfaceShell::new("Notes.txt", text)?;
    copy(&shell.fixture, texts);
    Ok(shell)
}

/// Presses `keys` in the window and lets it draw what came of them.
fn press(shell: &mut SurfaceShell, keys: &str) {
    shell.window.simulate_keystrokes(keys);
    shell.draw();
    shell.draw();
}

/// Covers MENUBAR-060 and MENUBAR-063: the keys open the list at the caret, below its line, with its title above it, with the newest text selected and with the
/// whole of that beside it, level with its row. The text stays as it is.
#[test]
fn show_clipboard_history_when_pressed_should_open_the_list_with_the_newest_selected() {
    // Arrange
    let mut shell = shell_with("one\ntwo\n", &["first", "second"]).expect("the file opens");

    // Act
    press(&mut shell, "ctrl-shift-v");

    // Assert
    assert_eq!(selected_text(&shell.fixture).as_deref(), Some("second"));
    assert_eq!(shell.fixture.text(), "one\ntwo\n");
    let menu = shell.window.debug_bounds("menu-0").expect("the list is drawn");
    assert!(menu.size.height > px(0.0) && shell.window.debug_bounds(SECOND_ROW).is_some(), "{menu:?}");
    let title = shell.window.debug_bounds("menu-title").expect("the title is drawn");
    assert!(title.top() < menu.top() && title.left() == menu.left() && title.right() < menu.right(), "{title:?}, {menu:?}");
    let level = |open: &mut SurfaceShell, row: &'static str| {
        let whole = open.window.debug_bounds("clipboard-history-text").expect("the whole text is drawn");
        let row = open.window.debug_bounds(row).expect("the row is drawn");
        (whole.left() > menu.right() || whole.right() < menu.left(), (whole.top() - row.top()).abs() < row.size.height)
    };
    assert_eq!(level(&mut shell, "menu-0-row-0"), (true, true));
    press(&mut shell, "down");
    assert_eq!(level(&mut shell, SECOND_ROW), (true, true));
}

/// Covers MENUBAR-061: the same keys leave the list as it is; the arrow keys go through it, and on at the other end.
#[test]
fn show_clipboard_history_when_pressed_again_should_leave_the_list_as_it_is() {
    // Arrange
    let mut shell = shell_with("text", &["first", "second", "third"]).expect("the file opens");
    press(&mut shell, "ctrl-shift-v");

    // Act
    let mut seen = Vec::new();
    for keys in ["ctrl-shift-v", "down", "ctrl-shift-v", "down", "down", "up"] {
        press(&mut shell, keys);
        seen.push(selected_text(&shell.fixture).unwrap_or_default());
    }

    // Assert
    assert_eq!(seen, ["third", "second", "second", "first", "third", "first"]);
    assert_eq!(shell.fixture.text(), "text");
}

/// Covers MENUBAR-060 and MENUBAR-062: opening the list and closing it with Esc leaves on the clipboard what another program put there.
#[test]
fn show_clipboard_history_when_another_program_copied_should_leave_the_clipboard() {
    // Arrange
    let mut shell = shell_with("text", &["first"]).expect("the file opens");
    shell.fixture.context.write_to_clipboard(ClipboardItem::new_string("from elsewhere".to_owned()));
    let on_clipboard = |open: &SurfaceShell| open.fixture.context.read_from_clipboard().and_then(|item| item.text());

    // Act
    press(&mut shell, "ctrl-shift-v");
    let while_open = (selected_text(&shell.fixture), on_clipboard(&shell));
    press(&mut shell, "escape");

    // Assert
    assert_eq!(while_open, (Some("first".to_owned()), Some("from elsewhere".to_owned())));
    assert_eq!(on_clipboard(&shell).as_deref(), Some("from elsewhere"));
}

/// Covers MENUBAR-062: a digit pastes the text of its row at once and closes the list. One without a row and a letter do nothing, and the list stays.
#[test]
fn show_clipboard_history_when_a_character_is_typed_should_take_only_the_digits_of_rows() {
    for (keys, expected, is_open) in [("1", "third", false), ("3", "first", false), ("4", "", true), ("0", "", true), ("x", "", true)] {
        // Arrange
        let mut shell = shell_with("", &["first", "second", "third"]).expect("the file opens");
        press(&mut shell, "ctrl-shift-v");

        // Act
        press(&mut shell, keys);

        // Assert
        assert_eq!((shell.fixture.text().as_str(), selected_text(&shell.fixture).is_some()), (expected, is_open), "case: {keys}");
    }
}

/// Covers MENUBAR-062: Enter pastes the selected text in place of the selection as one step to undo, and closes the list. The text is on the clipboard then and
/// first in the history.
#[test]
fn show_clipboard_history_when_enter_is_pressed_should_paste_the_selected_text() {
    // Arrange
    let mut shell = shell_with("one two", &["first", "second"]).expect("the file opens");
    shell.fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "3")]);
    press(&mut shell, "ctrl-shift-v");
    press(&mut shell, "down");

    // Act
    press(&mut shell, "enter");

    // Assert
    let pasted = shell.fixture.text();
    let newest = history(&shell.fixture).pointer("/entries/0/text").cloned();
    shell.fixture.run("edit.undo", &[]);
    assert_eq!((pasted.as_str(), shell.fixture.text().as_str()), ("first two", "one two"));
    assert_eq!((selected_text(&shell.fixture), newest), (None, Some(json!("first"))));
    assert_eq!(shell.fixture.context.read_from_clipboard().and_then(|item| item.text()).as_deref(), Some("first"));
}

/// Covers MENUBAR-062: a click on a row pastes its text.
#[test]
fn show_clipboard_history_when_a_row_is_clicked_should_paste_its_text() {
    // Arrange
    let mut shell = shell_with("", &["first", "second"]).expect("the file opens");
    press(&mut shell, "ctrl-shift-v");
    let row = shell.window.debug_bounds(SECOND_ROW).expect("the row is drawn").center();

    // Act
    shell.window.simulate_click(row, Modifiers::none());
    shell.draw();

    // Assert
    assert_eq!((shell.fixture.text().as_str(), selected_text(&shell.fixture)), ("first", None));
}

/// Covers MENUBAR-062: Esc closes the list and changes nothing, and the keyboard is in the text again.
#[test]
fn show_clipboard_history_when_escape_is_pressed_should_close_the_list() {
    // Arrange
    let mut shell = shell_with("", &["first"]).expect("the file opens");
    press(&mut shell, "ctrl-shift-v");

    // Act
    press(&mut shell, "escape");

    // Assert
    let after = (shell.fixture.text(), selected_text(&shell.fixture));
    press(&mut shell, "y");
    assert_eq!(after, (String::new(), None));
    assert_eq!(shell.fixture.text(), "y");
}

/// Covers MENUBAR-060 and MENUBAR-063: with an empty history the command is enabled, opens nothing and says why.
#[test]
fn show_clipboard_history_when_nothing_was_copied_should_say_so() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Notes.txt", "text").expect("the file opens");
    fixture.context.write_to_clipboard(ClipboardItem::new_string("from elsewhere".to_owned()));

    // Act
    let outcome = fixture.run(SHOW, &[]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Failed { message: "Nothing was copied in Rustide yet.".to_owned() });
    assert_eq!(history(&fixture), json!({ "entries": [], "isOpen": false, "selected": null }));
}

/// Covers MENUBAR-064 and MENUBAR-057: without a window the commands open the list, paste a text by its number and close the list, and what the editor copies
/// is there.
#[test]
fn paste_from_clipboard_history_when_run_headless_should_paste_the_named_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("Notes.txt", "one two").expect("the file opens");
    for (anchor, head) in [("0", "3"), ("4", "7")] {
        fixture.run("editor.set-selection", &[("anchor", anchor), ("head", head)]);
        fixture.run("edit.copy", &[]);
    }

    // Act
    let shown = fixture.run(SHOW, &[]);
    let selected = selected_text(&fixture);
    let pasted = fixture.run(PASTE, &[("entry", &number_of(&fixture, "one"))]);

    // Assert
    assert_eq!((shown, selected.as_deref(), pasted), (CommandOutcome::Completed, Some("two"), CommandOutcome::Completed));
    assert_eq!((fixture.text().as_str(), selected_text(&fixture)), ("one one", None));
}

/// Covers MENUBAR-062, EDITOR-071 and EDITOR-101: a whole line goes above the line of the caret, and several carets each get the text, as with Paste.
#[test]
fn paste_from_clipboard_history_when_pasting_should_do_what_paste_does() {
    for (is_line, expected) in [(true, "one\none\ntwo\n"), (false, "Xone\nXtwo\n")] {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        fixture.open("Notes.txt", "one\ntwo\n").expect("the file opens");
        if is_line {
            fixture.run("edit.copy", &[]);
        } else {
            copy(&fixture, &["X"]);
            fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
            fixture.run("edit.insert-caret", &[("anchor", "4"), ("head", "4")]);
        }
        let number = history(&fixture).pointer("/entries/0/entry").map_or_default(Value::to_string);

        // Act
        let outcome = fixture.run(PASTE, &[("entry", &number)]);

        // Assert
        assert_eq!((outcome, fixture.text().as_str()), (CommandOutcome::Completed, expected), "case: {is_line}");
    }
}

/// Covers MENUBAR-062: a box that was copied goes in as a box, a line of it into each line.
#[test]
fn paste_from_clipboard_history_when_a_box_was_copied_should_paste_a_box() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.choose_setting("editor.box-selection", json!(true));
    fixture.open("Notes.txt", "one\ntwo\n").expect("the file opens");
    for id in ["editor.column-extend-down", "editor.column-extend-right", "edit.copy"] {
        fixture.run(id, &[]);
    }
    fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    let number = history(&fixture).pointer("/entries/0/entry").map_or_default(Value::to_string);

    // Act
    let outcome = fixture.run(PASTE, &[("entry", &number)]);

    // Assert
    assert_eq!((outcome, fixture.text().as_str()), (CommandOutcome::Completed, "oone\nttwo\n"));
}

/// Covers MENUBAR-062: a number that is missing, wrong or not in the history any more pastes nothing and says why.
#[test]
fn paste_from_clipboard_history_when_there_is_no_such_text_should_say_why() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let path = fixture.open("Notes.txt", "text").expect("the file opens").to_string_lossy().into_owned();
    copy(&fixture, &["first"]);

    for arguments in [vec![("path", path.as_str())], vec![("entry", "one")], vec![("entry", "99")]] {
        // Act
        let outcome = fixture.run(PASTE, &arguments);

        // Assert
        assert!(matches!(&outcome, CommandOutcome::Failed { message } if !message.is_empty()), "case: {arguments:?}: {outcome:?}");
        assert_eq!(fixture.text(), "text", "case: {arguments:?}");
    }
}

/// Covers MENUBAR-062 and MENUBAR-064: the list closes on its command, with an edit and with another document; without a list the command says so.
#[test]
fn show_clipboard_history_when_something_else_happens_should_close_the_list() {
    let closings: [(&str, Closing<'_>); 3] = [
        ("the command", &|fixture| drop(fixture.run(CLOSE, &[]))),
        ("an edit", &|fixture| drop(fixture.run("editor.insert-text", &[("text", "x")]))),
        ("another document", &|fixture| drop(fixture.open("Other.txt", "other"))),
    ];
    for (case, close) in closings {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        fixture.open("Notes.txt", "text").expect("the file opens");
        copy(&fixture, &["first"]);
        fixture.run(SHOW, &[]);
        let was_open = selected_text(&fixture).is_some();

        // Act
        close(&fixture);

        // Assert
        assert!(was_open && selected_text(&fixture).is_none(), "case: {case}");
        assert!(matches!(fixture.run(CLOSE, &[]), CommandOutcome::Failed { .. }), "case: {case}");
    }
}

/// Covers MENUBAR-063: in a document that is not on the screen the list does not open.
#[test]
fn show_clipboard_history_when_the_document_is_not_on_the_screen_should_say_so() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let hidden = fixture.open("Notes.txt", "text").expect("the file opens").to_string_lossy().into_owned();
    fixture.open("Other.txt", "other").expect("the file opens");
    copy(&fixture, &["first"]);

    // Act
    let outcome = fixture.run(SHOW, &[("path", &hidden)]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Failed { message: "The document is not on the screen.".to_owned() });
}

/// Covers MENUBAR-064: a long text is cut in the state, which says so and how long it is.
#[test]
fn clipboard_history_state_when_a_text_is_long_should_cut_it() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let (whole, long) = ("a".repeat(2_000), "é".repeat(2_001));

    // Act
    copy(&fixture, &[&whole, &long]);

    // Assert
    let entries = history(&fixture).get("entries").cloned().unwrap_or_default();
    assert_eq!(entries.pointer("/0/text"), Some(&json!("é".repeat(2_000))));
    assert_eq!((entries.pointer("/0/isCut"), entries.pointer("/0/byteCount")), (Some(&json!(true)), Some(&json!(long.len()))));
    assert_eq!((entries.pointer("/1/text"), entries.pointer("/1/isCut")), (Some(&json!(whole)), Some(&json!(false))));
}

/// Covers MENUBAR-064 and MCPOPTIONS-060: without the permission an agent reads nothing of the history, not even how many texts there are, and with it all.
#[test]
fn clipboard_history_state_when_an_agent_reads_should_need_the_permission() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    copy(&fixture, &["hunter2"]);
    let read = |names: BTreeSet<&'static str>| {
        let state = fixture.context.update(|app| {
            CommandDispatcher::run_with_permissions(app, CommandOrigin::Agent(None), names, |agent_app| {
                StateRegistry::read(agent_app, "edit.clipboard-history")
            })
        });
        state.unwrap_or_default()
    };

    // Act
    let (without, with) = (read(BTreeSet::new()), read(BTreeSet::from([READ_THE_CLIPBOARD.name])));

    // Assert
    let keys: Vec<&String> = without.as_object().map_or_default(|state| state.keys().collect());
    assert_eq!(keys, ["withheld"]);
    assert!(without.to_string().contains(READ_THE_CLIPBOARD.name) && !without.to_string().contains("hunter2"), "{without}");
    assert_eq!(with.pointer("/entries/0/text"), Some(&json!("hunter2")));
}
