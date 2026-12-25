//! Integration tests for the context menu of the file's tab above a peek view (PEEK-028): its rows, opening it with the mouse, and what each row does.

use std::{fs, path::Path};

use gpui::{Modifiers, point, px};
use rustide_commands::CommandOutcome;
use serde_json::{Value, json};

use crate::{
    editor_context_menu::right_click,
    editor_fixture::EditorFixture,
    peek_definition::{peek, peeking_fixture_on, peeking_shell_on, run_peek},
    split_editor::bounds,
    text_surface_shell::SurfaceShell,
};

/// The text of the document that is peeked from, with the name `Target` at byte 12.
const USE: &str = "class Use { Target target; }\nclass Other;\n";

/// Saves the file that the peek view shows.
const SAVE: &str = "editor.peek-save";

/// Copies the path of the file that the peek view shows.
const COPY_FULL_PATH: &str = "editor.peek-copy-full-path";

/// Opens the folder of the file that the peek view shows.
const OPEN_CONTAINING_FOLDER: &str = "editor.peek-open-containing-folder";

/// Opens a window with a peek view on the file `Target.cs`, in a split editor when `is_split` says so.
///
/// # Errors
///
/// Returns why the window could not be set up or a file could not be written or opened.
fn peeked_shell(is_split: bool) -> Result<SurfaceShell, String> {
    let (mut shell, _service, _target) = peeking_shell_on(USE)?;
    shell.run("editor.set-selection", &[("anchor", "12"), ("head", "12")]);
    if is_split {
        shell.run("window.split-editor", &[]);
    }
    shell.run("edit.peek-definition", &[]);
    shell.draw();
    Ok(shell)
}

/// Opens the file at `target` as a document, writes `text` at its start without saving, and goes back to the document at `source`.
fn change_in_a_tab(fixture: &EditorFixture, target: &Path, source: &str, text: &str) {
    fixture.run("file.open-file", &[("path", &target.display().to_string())]);
    fixture.settle();
    fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
    fixture.type_text(text);
    fixture.run("file.open-file", &[("path", source)]);
    fixture.settle();
}

/// Returns the rows of the menu, as the state of the active document lists them.
fn rows(fixture: &EditorFixture) -> Vec<Value> {
    peek(fixture).get("tabMenu").and_then(Value::as_array).cloned().unwrap_or_default()
}

/// Returns whether a context menu of the active document is open.
fn is_menu_open(shell: &SurfaceShell) -> bool {
    shell.fixture.state().get("isContextMenuOpen") == Some(&json!(true))
}

/// Covers PEEK-028 and AGENTS.md rule 61: the four rows, without separators, with the name of the file, the keys and the icons.
#[test]
fn tab_menu_when_read_as_state_should_list_the_four_rows() {
    // Arrange
    let (fixture, _service, _target) = peeking_fixture_on(USE).expect("the fixture can be set up");

    // Act
    run_peek(&fixture);

    // Assert
    let shown = rows(&fixture);
    let fields = |name: &str| shown.iter().map(|row| row[name].clone()).collect::<Vec<Value>>();
    assert_eq!(fields("command"), [json!(SAVE), json!(COPY_FULL_PATH), json!(OPEN_CONTAINING_FOLDER), json!("editor.peek-promote")]);
    assert_eq!(fields("label"), [json!("Save Target.cs"), json!("Copy Full Path"), json!("Open Containing Folder"), json!("Keep Tab Open")]);
    assert_eq!(fields("shortcut"), [json!("Ctrl+S"), Value::Null, Value::Null, json!("Ctrl+Alt+Home")]);
    assert_eq!(fields("isImplemented"), [json!(true), json!(true), json!(false), json!(true)], "AGENTS.md rule 30");
    assert_eq!(shown[0]["isEnabled"], json!(false), "no tab has the file, so there is nothing to save");
    assert_eq!((&shown[1]["isEnabled"], &shown[3]["isEnabled"]), (&json!(true), &json!(true)));
    let icons = [SAVE, COPY_FULL_PATH, OPEN_CONTAINING_FOLDER, "editor.peek-promote"].map(|id| fixture.command(id).and_then(|command| command.icon));
    assert_eq!(icons, [Some("save"), Some("copy"), None, Some("keep-tab-open")]);
}

/// Covers PEEK-028: a right click on the tab opens the menu at the pointer, in an editor of one pane and in a split one, and moves no caret. Esc closes it and
/// leaves the view open.
#[test]
fn tab_menu_when_the_tab_is_pressed_with_the_right_button_should_open_until_escape() {
    for is_split in [false, true] {
        // Arrange
        let mut shell = peeked_shell(is_split).expect("the window can be set up");
        let before = (peek(&shell.fixture)["editor"]["caret"].clone(), shell.fixture.selection());
        let name = bounds(&mut shell, "peek-file-tab");
        let pressed = point(name.left() + px(8.0), name.center().y);

        // Act
        right_click(&mut shell, pressed);
        let is_open = is_menu_open(&shell);
        let menu = bounds(&mut shell, "menu-0");
        let row_count = (0..6)
            .filter(|index| {
                shell.window.debug_bounds(["menu-0-row-0", "menu-0-row-1", "menu-0-row-2", "menu-0-row-3", "menu-0-row-4", "menu-0-row-5"][*index]).is_some()
            })
            .count();
        shell.window.simulate_keystrokes("escape");
        shell.draw();

        // Assert
        assert!(is_open, "split: {is_split}");
        let is_beside = menu.left() <= pressed.x && pressed.x <= menu.right() && (menu.top() - pressed.y).abs() < px(3.0);
        assert!(is_beside, "split: {is_split}: at the pointer, moved to the left as far as the window needs: {menu:?} at {pressed:?}");
        assert_eq!(row_count, 4, "split: {is_split}: the rows of this menu, not those of the text");
        assert!(!is_menu_open(&shell), "split: {is_split}: Esc closes the menu");
        assert!(peek(&shell.fixture).is_object(), "split: {is_split}: and leaves the view");
        assert_eq!((peek(&shell.fixture)["editor"]["caret"].clone(), shell.fixture.selection()), before, "split: {is_split}: no caret moved");
    }
}

/// Covers PEEK-028: the empty part of the strip has no menu.
#[test]
fn tab_menu_when_the_empty_part_of_the_strip_is_pressed_should_stay_closed() {
    // Arrange
    let mut shell = peeked_shell(false).expect("the window can be set up");
    let (view, tab) = (bounds(&mut shell, "editor-embedded"), bounds(&mut shell, "peek-file-tab"));

    // Act
    right_click(&mut shell, point(view.left() + px(40.0), tab.center().y));

    // Assert
    assert!(!is_menu_open(&shell));
}

/// Covers PEEK-028 and PEEK-011: the row Keep Tab Open does what the button Promote to Document does.
#[test]
fn keep_tab_open_when_its_row_is_clicked_should_open_the_file_as_a_document() {
    // Arrange
    let mut shell = peeked_shell(false).expect("the window can be set up");
    let name = bounds(&mut shell, "peek-file-tab");
    right_click(&mut shell, point(name.left() + px(8.0), name.center().y));
    let row = bounds(&mut shell, "menu-0-row-3");

    // Act
    shell.window.simulate_click(row.center(), Modifiers::none());
    shell.draw();

    // Assert
    assert!(shell.fixture.active_path().is_some_and(|path| path.ends_with("Target.cs")), "{:?}", shell.fixture.active_path());
}

/// Covers PEEK-028: Save writes the document that has the file open, and not the document around the view.
#[test]
fn peek_save_when_a_tab_has_the_file_should_save_that_document_alone() {
    // Arrange
    let (fixture, _service, target) = peeking_fixture_on(USE).expect("the fixture can be set up");
    let source = fixture.active_path().expect("a document is active");
    change_in_a_tab(&fixture, &target, &source, "// changed\n");
    fixture.type_text("x");
    fixture.run("editor.set-selection", &[("anchor", "13"), ("head", "13")]);
    run_peek(&fixture);
    let is_enabled = rows(&fixture)[0]["isEnabled"].clone();
    let before = fs::read_to_string(&target).expect("the file is there");

    // Act
    let outcome = fixture.run(SAVE, &[]);
    fixture.settle();
    let again = fixture.run(SAVE, &[]);

    // Assert
    assert_eq!((is_enabled, outcome), (json!(true), CommandOutcome::Completed));
    assert!(!before.contains("// changed"));
    assert!(fs::read_to_string(&target).expect("the file is there").starts_with("// changed\n"));
    assert_eq!(fs::read_to_string(&source).expect("the file is there"), USE, "the document around the view is not saved");
    assert_eq!(again, CommandOutcome::Completed, "an unchanged document has nothing to write, as with Save (FILECMD-024)");
}

/// Covers PEEK-028: without a tab on the file Save does nothing.
#[test]
fn peek_save_when_no_tab_has_the_file_should_not_run() {
    // Arrange
    let (fixture, _service, target) = peeking_fixture_on(USE).expect("the fixture can be set up");
    run_peek(&fixture);
    let before = fs::read_to_string(&target).expect("the file is there");

    // Act
    let outcome = fixture.run(SAVE, &[]);

    // Assert
    assert!(!matches!(outcome, CommandOutcome::Completed), "{outcome:?}");
    assert_eq!(fs::read_to_string(&target).expect("the file is there"), before);
}

/// Covers PEEK-028: Ctrl+S means the file in the view while that has the keyboard, and the document otherwise.
#[test]
fn ctrl_s_when_the_peek_view_has_the_keyboard_should_save_the_file_that_it_shows() {
    for is_inside in [true, false] {
        // Arrange
        let (mut shell, _service, target) = peeking_shell_on(USE).expect("the window can be set up");
        let source = shell.fixture.active_path().expect("a document is active");
        change_in_a_tab(&shell.fixture, &target, &source, "// changed\n");
        shell.draw();
        shell.run("editor.set-selection", &[("anchor", "0"), ("head", "0")]);
        shell.fixture.type_text("/**/");
        shell.run("editor.set-selection", &[("anchor", "16"), ("head", "16")]);
        shell.run("edit.peek-definition", &[]);
        if !is_inside {
            shell.run("editor.peek-switch-focus", &[]);
        }
        shell.draw();

        // Act
        shell.window.simulate_keystrokes("ctrl-s");
        shell.fixture.settle();

        // Assert
        let is_saved = |path: &Path, start: &str| fs::read_to_string(path).is_ok_and(|text| text.starts_with(start));
        assert!(peek(&shell.fixture).is_object(), "keyboard inside: {is_inside}: the view is open");
        assert_eq!((is_saved(&target, "// changed"), is_saved(Path::new(&source), "/**/")), (is_inside, !is_inside), "keyboard inside: {is_inside}");
    }
}

/// Covers PEEK-028: Copy Full Path puts the path of the file in the view on the clipboard.
#[test]
fn peek_copy_full_path_when_a_view_is_open_should_copy_the_path_of_its_file() {
    // Arrange
    let (fixture, _service, target) = peeking_fixture_on(USE).expect("the fixture can be set up");
    run_peek(&fixture);

    // Act
    let outcome = fixture.run(COPY_FULL_PATH, &[]);

    // Assert
    let copied = fixture.context.read_from_clipboard().and_then(|item| item.text());
    assert_eq!((outcome, copied), (CommandOutcome::Completed, Some(target.display().to_string())));
}

/// Covers PEEK-028: without a peek view none of the commands runs, and the one that does nothing yet never says that it did something.
#[test]
fn tab_menu_commands_when_there_is_nothing_to_act_on_should_not_complete() {
    // Arrange
    let (fixture, _service, _target) = peeking_fixture_on(USE).expect("the fixture can be set up");

    // Act
    let without_view = [SAVE, COPY_FULL_PATH, OPEN_CONTAINING_FOLDER].map(|id| fixture.run(id, &[]));
    run_peek(&fixture);
    let folder = fixture.run(OPEN_CONTAINING_FOLDER, &[]);

    // Assert
    assert!(without_view.iter().chain([&folder]).all(|outcome| !matches!(outcome, CommandOutcome::Completed)), "{without_view:?}, {folder:?}");
}
