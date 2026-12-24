//! Integration tests for showing characters that cannot be seen (specs/editor/invisible-characters.md): the settings, the command and the state.

use rustide_commands::{CommandAvailability, CommandId, CommandOutcome};
use rustide_user_interface::{CommandDispatcher, StateRegistry};
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    peek_definition::{peek, peeking_fixture_on, run_peek},
};

/// Edit > Advanced > View White Space.
const VIEW_WHITE_SPACE: &str = "edit.view-white-space";

/// Returns what the state of the active document of `fixture` says at `name` about the characters that cannot be seen, or `null`.
fn shown(fixture: &EditorFixture, name: &str) -> Value {
    fixture.state().get("invisibleCharacters").and_then(|fields| fields.get(name)).cloned().unwrap_or(Value::Null)
}

/// Returns what the state of the editor inside the peek view of the active document says at `name` about the characters that cannot be seen, or `null`.
fn shown_inside(fixture: &EditorFixture, name: &str) -> Value {
    peek(fixture).pointer(&format!("/editor/invisibleCharacters/{name}")).cloned().unwrap_or(Value::Null)
}

/// Covers INVISCHAR-004: the command has its name and its keys, and can be used only while a document is there.
#[test]
fn view_white_space_when_registered_should_have_its_keys_and_need_a_document() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let is_enabled = || fixture.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(VIEW_WHITE_SPACE)));

    // Act
    let command = fixture.command(VIEW_WHITE_SPACE).expect("the command is registered");
    let without_document = is_enabled();
    fixture.open("Plain.txt", "a b").expect("the file opens");
    let with_document = is_enabled();

    // Assert
    assert_eq!((command.label, command.shortcut, command.availability), ("View White Space", Some("Ctrl+E, S"), CommandAvailability::Available));
    assert!(fixture.context.read(|app| CommandDispatcher::is_implemented(app, CommandId::new(VIEW_WHITE_SPACE))), "AGENTS.md rule 30");
    assert_eq!((without_document, with_document), (false, true));
}

/// Covers INVISCHAR-002, INVISCHAR-004, INVISCHAR-040 and INVISCHAR-041: the command turns white space on and off in every open editor and in the peek view,
/// and neither the text nor the caret changes.
#[test]
fn view_white_space_when_run_should_show_and_hide_white_space_in_every_open_editor() {
    // Arrange
    let (fixture, _service, _target) = peeking_fixture_on("class Use { Target target; }\n").expect("the fixture can be set up");
    run_peek(&fixture);
    let use_path = fixture.active_path().expect("a document is open");
    let before = (fixture.text(), fixture.selection(), fixture.version());
    let mut seen = vec![(shown(&fixture, "viewsWhiteSpace"), shown_inside(&fixture, "viewsWhiteSpace"))];

    // Act
    let outcomes = [(); 2].map(|()| {
        let outcome = fixture.run(VIEW_WHITE_SPACE, &[]);
        seen.push((shown(&fixture, "viewsWhiteSpace"), shown_inside(&fixture, "viewsWhiteSpace")));
        outcome
    });
    let after = (fixture.text(), fixture.selection(), fixture.version());
    fixture.open("Other.txt", "\tx").expect("the file opens");
    fixture.run(VIEW_WHITE_SPACE, &[]);
    let in_other = shown(&fixture, "viewsWhiteSpace");
    fixture.run("file.open-file", &[("path", &use_path)]);
    let in_first = shown(&fixture, "viewsWhiteSpace");

    // Assert
    assert_eq!(outcomes, [CommandOutcome::Completed, CommandOutcome::Completed]);
    assert_eq!(seen, [false, true, false].map(|is_on| (json!(is_on), json!(is_on))), "the document and the peek view");
    assert_eq!(after, before);
    assert_eq!((in_other, in_first), (json!(true), json!(true)), "a document that is not in front follows as well");
}

/// Covers INVISCHAR-004 and INVISCHAR-040: what the command chose is kept, and a document opened after the next start shows it.
#[test]
fn view_white_space_when_rustide_starts_again_should_be_as_it_was_left() {
    // Arrange
    let folder = tempfile::tempdir().expect("a temporary folder can be created");
    let start = || EditorFixture::with_settings_folder(Some(folder.path())).expect("the shell can be set up");
    let fixture = start();
    fixture.open("Plain.txt", "a b").expect("the file opens");

    // Act
    fixture.run(VIEW_WHITE_SPACE, &[]);
    fixture.quit();
    let again = start();
    again.open("Plain.txt", "a b").expect("the file opens");

    // Assert
    assert_eq!(shown(&again, "viewsWhiteSpace"), json!(true));
}

/// Covers INVISCHAR-004: each setting has its default and its place on the page Text Editor > General, and agents may change it.
#[test]
fn options_settings_when_read_should_list_the_settings_of_invisible_characters_on_their_page() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let expected = [("editor.view-white-space", "View whitespace", false)];

    // Act
    let settings = fixture.context.read(|app| StateRegistry::read(app, "options.settings")).unwrap_or(Value::Null);

    // Assert
    let all = settings.as_array().cloned().unwrap_or_default();
    for (name, label, default) in expected {
        let setting = all.iter().find(|each| each.get("name") == Some(&json!(name))).cloned().unwrap_or_default();
        let fields = ["label", "page", "default", "value", "isForUserOnly"].map(|field| setting.get(field).cloned().unwrap_or(Value::Null));
        assert_eq!(fields, [json!(label), json!("text-editor.general"), json!(default), json!(default), json!(false)], "{name}");
    }
}
