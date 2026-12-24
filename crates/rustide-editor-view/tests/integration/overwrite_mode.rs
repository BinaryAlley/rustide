//! Integration tests for the overwrite mode of the text editor (specs/editor/overwrite-mode.md).

use std::{fs, path::Path};

use gpui::{Quad, px, size};
use rustide_commands::{CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_theme::{ThemeColor, ThemeColors};
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    peek_definition::{click, peek, peeking_shell_on},
    text_surface_shell::SurfaceShell,
};

/// The command that switches.
const TOGGLE: &str = "edit.toggle-overwrite-mode";

/// The setting that shows the item in the bottom bar.
const SHOW_TYPING_MODE: &str = "editor.show-typing-mode";

/// The item in the bottom bar.
const ITEM: &str = "editor-typing-mode";

/// Returns whether the active document of `fixture` overwrites, as automation reads it.
fn is_overwriting(fixture: &EditorFixture) -> Option<bool> {
    fixture.state().get("isOverwriting").and_then(Value::as_bool)
}

/// Returns the color of the wide caret: that of the thin one, at 45% opacity (THEMEDARK-580).
fn wide_caret(colors: &ThemeColors) -> ThemeColor {
    colors.caret.faded(0x73)
}

/// Returns the left edge and the width of each of `quads`, in physical pixels.
fn spans(quads: &[Quad]) -> Vec<(f32, f32)> {
    quads.iter().map(|quad| (quad.bounds.left().as_f32(), quad.bounds.size.width.as_f32())).collect()
}

/// Puts the caret at `offset` and draws.
fn put_caret(shell: &mut SurfaceShell, offset: usize) {
    shell.run("editor.set-selection", &[("anchor", &offset.to_string()), ("head", &offset.to_string())]);
}

/// Covers OVERWRITE-001, OVERWRITE-002 and OVERWRITE-040: the command switches the document in use or the one that it names, and changes no text.
#[test]
fn toggle_overwrite_mode_when_run_should_switch_only_the_document_it_is_for() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let first = fixture.open("first.txt", "abcd").expect("the file opens");
    fixture.open("second.txt", "efgh").expect("the file opens");
    let opened = is_overwriting(&fixture);

    // Act
    let switched = fixture.run(TOGGLE, &[]);
    let second = (is_overwriting(&fixture), fixture.state()["isModified"].clone(), fixture.version());
    let named = fixture.run(TOGGLE, &[("path", &first.to_string_lossy())]);
    let back = fixture.run(TOGGLE, &[]);
    let second_after = is_overwriting(&fixture);
    fixture.run("file.open-file", &[("path", &first.to_string_lossy())]);

    // Assert
    let command = fixture.command(TOGGLE).expect("the command is registered");
    assert_eq!((command.label, command.shortcut), ("Toggle Overwrite Mode", Some("Ins")));
    assert_eq!((opened, switched, named, back), (Some(false), CommandOutcome::Completed, CommandOutcome::Completed, CommandOutcome::Completed));
    assert_eq!(second, (Some(true), json!(false), 0), "the text is not changed");
    assert_eq!((second_after, is_overwriting(&fixture)), (Some(false), Some(true)), "each document has its own mode");
}

/// Covers OVERWRITE-010, OVERWRITE-012 and OVERWRITE-014 through commands, as an agent does it.
#[test]
fn insert_text_when_overwriting_should_replace_for_one_character_and_insert_for_more() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("notes.txt", "abcdef").expect("the file opens");
    fixture.run(TOGGLE, &[]);

    // Act
    fixture.type_text("xy");
    let typed = fixture.text();
    fixture.run("editor.insert-text", &[("text", "123")]);
    let inserted = fixture.text();
    fixture.run("edit.undo", &[]);
    fixture.run("edit.undo", &[]);

    // Assert
    assert_eq!((typed.as_str(), inserted.as_str(), fixture.text().as_str()), ("xycdef", "xy123cdef", "abcdef"));
}

/// Covers OVERWRITE-012: what is pasted is put in, and nothing behind it is lost.
#[test]
fn paste_when_overwriting_should_insert() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.open("notes.txt", "abcd").expect("the file opens");
    fixture.run("editor.set-selection", &[("anchor", "0"), ("head", "1")]);
    fixture.run("edit.copy", &[]);
    fixture.run("editor.set-selection", &[("anchor", "2"), ("head", "2")]);
    fixture.run(TOGGLE, &[]);

    // Act
    fixture.run("edit.paste", &[]);

    // Assert
    assert_eq!(fixture.text(), "abacd");
}

/// Covers OVERWRITE-001: the key switches the editor that has the keyboard, and what is typed then replaces.
#[test]
fn insert_key_when_pressed_should_switch_what_typing_does() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", "abcdef").expect("the window can be opened");

    // Act
    shell.window.simulate_keystrokes("insert");
    shell.window.simulate_input("xy");
    let overwritten = shell.fixture.text();
    shell.window.simulate_keystrokes("insert");
    shell.window.simulate_input("z");

    // Assert
    assert_eq!((overwritten.as_str(), shell.fixture.text().as_str()), ("xycdef", "xyzcdef"));
}

/// Covers OVERWRITE-001 with GITBASE-098: a document that is closed to an agent stays as it is.
#[test]
fn toggle_overwrite_mode_when_an_agent_may_not_change_the_document_should_be_refused() {
    for (origin, expected) in [(CommandOrigin::Agent(None), false), (CommandOrigin::User, true)] {
        // Arrange
        let settings_folder = tempfile::tempdir().expect("a folder can be made");
        let path = settings_folder.path().join("notes.txt");
        fs::write(&path, "abcd").expect("the file can be written");
        let fixture = EditorFixture::with_settings_folder(Some(settings_folder.path())).expect("the shell can be set up");
        fixture.run("file.open-file", &[("path", &path.to_string_lossy())]);

        // Act
        let outcome = fixture.context.update(|app| {
            CommandDispatcher::run_for(app, origin, |origin_app| CommandDispatcher::run(CommandId::new(TOGGLE), &CommandArguments::default(), origin_app))
        });

        // Assert
        assert_eq!((outcome == CommandOutcome::Completed, is_overwriting(&fixture)), (expected, Some(expected)), "{origin:?}: {outcome:?}");
    }
}

/// Covers OVERWRITE-002: both panes of a split editor have the mode of the document.
#[test]
fn toggle_overwrite_mode_when_the_editor_is_split_should_be_for_both_panes() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", "abcdef").expect("the window can be opened");
    shell.run("window.split-editor", &[]);
    shell.run(TOGGLE, &[]);

    // Act
    shell.run("window.next-split-pane", &[]);
    put_caret(&mut shell, 1);
    shell.window.simulate_input("x");
    shell.draw();

    // Assert
    assert_eq!((shell.fixture.text().as_str(), is_overwriting(&shell.fixture)), ("axcdef", Some(true)));
}

/// Covers OVERWRITE-002 and OVERWRITE-030: the editor in a peek view has no mode to switch, no item, and leaves that of the document alone.
#[test]
fn toggle_overwrite_mode_when_the_peek_view_has_the_keyboard_should_say_that_its_text_cannot_be_changed() {
    // Arrange
    let (mut shell, _service, _target) = peeking_shell_on("class Use { Target target; }\n").expect("the window can be set up");
    put_caret(&mut shell, 12);
    shell.run(TOGGLE, &[]);
    let place_before = shell.window.debug_bounds(ITEM).map(|bounds| bounds.top());
    shell.run("edit.peek-definition", &[]);
    shell.draw();

    // Act
    let outcome = shell.fixture.run(TOGGLE, &[]);
    shell.draw();

    // Assert
    assert_ne!(peek(&shell.fixture), Value::Null, "the view is open");
    assert!(matches!(outcome, CommandOutcome::Failed { .. }), "{outcome:?}");
    assert_eq!((is_overwriting(&shell.fixture), place_before.is_some()), (Some(true), true));
    assert_eq!(shell.window.debug_bounds(ITEM).map(|bounds| bounds.top()), place_before, "only the document's own bar has the item");
}

/// Covers OVERWRITE-020 and OVERWRITE-021: the caret covers the character that typing would replace, a tab with all of its columns, and is thin elsewhere.
#[test]
fn caret_when_overwriting_should_be_as_wide_as_the_character_that_typing_would_replace() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", "a\tb\n").expect("the window can be opened");
    let thin_while_inserting = (shell.painted(|colors| colors.caret).len(), shell.painted(wide_caret).len());
    shell.run(TOGGLE, &[]);

    // Act
    let mut on_letter = shell.painted(wide_caret);
    let thin_on_letter = shell.painted(|colors| colors.caret).len();
    put_caret(&mut shell, 1);
    let on_tab = shell.painted(wide_caret);
    put_caret(&mut shell, 3);
    let at_line_end = (shell.painted(|colors| colors.caret).len(), shell.painted(wide_caret).len());
    shell.run("editor.set-selection", &[("anchor", "0"), ("head", "1")]);
    let with_selection = (shell.painted(|colors| colors.caret).len(), shell.painted(wide_caret).len());

    // Assert
    on_letter.extend(on_tab);
    let [(letter_left, letter_width), (tab_left, tab_width)] = spans(&on_letter)[..] else { panic!("one wide caret each: {on_letter:?}") };
    assert!((tab_left - letter_left - letter_width).abs() < 0.1, "the caret covers the letter up to the tab");
    // Both edges are drawn on whole pixels.
    assert!((tab_width - 3.0 * letter_width).abs() < 2.0, "from column 1 the tab spans three columns: {tab_width}, and a letter {letter_width}");
    let thin = (thin_while_inserting.0, 0);
    assert_eq!((thin_while_inserting, at_line_end, with_selection), (thin, thin, thin));
    assert_eq!(thin_on_letter + 1, thin_while_inserting.0, "the thin caret gives way to the wide one");
}

/// Covers OVERWRITE-030: the item is there only while the document overwrites, and nothing is kept free for it before.
#[test]
fn typing_mode_item_when_the_mode_changes_should_come_and_go_with_overwriting() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", "abcdef").expect("the window can be opened");
    let seen = |surface: &mut SurfaceShell| [ITEM, "editor-caret-position"].map(|item| surface.window.debug_bounds(item));
    let inserting = seen(&mut shell);
    shell.fixture.choose_setting(SHOW_TYPING_MODE, json!(false));
    shell.draw();
    let switched_off = seen(&mut shell);
    shell.fixture.choose_setting(SHOW_TYPING_MODE, json!(true));

    // Act
    shell.run(TOGGLE, &[]);
    let overwriting = seen(&mut shell);
    shell.run(TOGGLE, &[]);

    // Assert
    assert_eq!((inserting[0], overwriting[0].is_some()), (None, true));
    assert_eq!((seen(&mut shell), switched_off), (inserting, inserting));
    assert!(overwriting[1].map(|bounds| bounds.left()) < inserting[1].map(|bounds| bounds.left()), "it takes room only then");
}

/// Covers OVERWRITE-030: a click on the item switches back to inserting, with which it goes, and leaves the keyboard in the text.
#[test]
fn typing_mode_item_when_clicked_should_switch_back_and_leave_the_keyboard_in_the_text() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", "abcdef").expect("the window can be opened");
    shell.window.simulate_keystrokes("insert");
    shell.draw();
    let before = shell.window.debug_bounds(ITEM).expect("the item is shown while overwriting");
    let position = shell.window.debug_bounds("editor-caret-position").expect("the caret position is shown");

    // Act
    click(&mut shell, before.center(), gpui::Modifiers::none());
    let after = shell.window.debug_bounds(ITEM);
    shell.window.simulate_input("x");

    // Assert
    assert_eq!((is_overwriting(&shell.fixture), after), (Some(false), None));
    assert_eq!(shell.fixture.text(), "xabcdef");
    assert!(before.left() >= position.right(), "right of the caret position");
}

/// Covers OVERWRITE-030: a bar that is too narrow for everything leaves the item out, and shows it again when it has room.
#[test]
fn typing_mode_item_when_the_window_is_narrow_should_give_way_to_the_rest_of_the_bar() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", "abcdef").expect("the window can be opened");
    shell.run(TOGGLE, &[]);

    // Act
    let seen = [1_600.0, 200.0, 1_600.0].map(|width| {
        shell.window.simulate_resize(size(px(width), px(1_000.0)));
        shell.draw();
        (shell.window.debug_bounds(ITEM).is_some(), shell.window.debug_bounds("editor-caret-position").is_some())
    });

    // Assert
    assert_eq!(seen, [(true, true), (false, true), (true, true)]);
}

/// Covers OVERWRITE-031: the setting shows and hides the item at once, and the key works without it.
#[test]
fn show_typing_mode_when_changed_should_show_or_hide_the_item_at_once() {
    // Arrange
    let mut shell = SurfaceShell::new("notes.txt", "abcdef").expect("the window can be opened");
    shell.run(TOGGLE, &[]);

    // Act
    let seen: Vec<bool> = [false, true, false]
        .into_iter()
        .map(|is_on| {
            shell.fixture.choose_setting(SHOW_TYPING_MODE, json!(is_on));
            shell.draw();
            shell.window.debug_bounds(ITEM).is_some()
        })
        .collect();
    shell.window.simulate_keystrokes("insert");

    // Assert
    assert_eq!((seen, is_overwriting(&shell.fixture)), (vec![false, true, false], Some(false)));
    let listed = shell.fixture.context.read(|app| StateRegistry::read(app, "options.settings")).unwrap_or_default();
    let all = listed.as_array().cloned().unwrap_or_default();
    let setting = all.iter().find(|each| each["name"] == json!(SHOW_TYPING_MODE)).cloned().unwrap_or_default();
    assert_eq!((&setting["default"], &setting["page"]), (&json!(true), &json!("text-editor.general")));
    assert_eq!((&setting["label"], &setting["isForUserOnly"]), (&json!("Insert/Overwrite"), &json!(false)));
    assert!(Path::new(&shell.fixture.active_path().unwrap_or_default()).ends_with("notes.txt"));
}
