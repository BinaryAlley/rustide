//! Integration tests for the command that moves the selection to another place (specs/editor/text-drag.md): within a document, between documents, between the
//! panes of a split editor, out of the peek view, for AI agents, and what it refuses.

use std::{fs, path::Path};

use gpui::App;
use rustide_commands::{AgentConnectionId, CommandArguments, CommandId, CommandOrigin, CommandOutcome};
use rustide_user_interface::{AgentFolders, CommandDispatcher, FolderPlace, StateRegistry};
use serde_json::{Value, json};

use crate::{
    editor_fixture::EditorFixture,
    peek_definition::{peek, peeking_fixture_on, run_peek},
};

/// The command.
const MOVE_SELECTION: &str = "editor.move-selection";

/// The connection of the agent that works in the shell.
const CONNECTION: AgentConnectionId = AgentConnectionId::new(1);

/// The agent that works in the shell.
const AGENT: CommandOrigin = CommandOrigin::Agent(Some(CONNECTION));

/// A document that is peeked from: a use of `Target` at byte 12.
const USE: &str = "class Use { Target target; }\nclass Other;\n";

/// What the command cannot do: its name, the anchor and the head of the selection, and the arguments.
type RefusedCase = (&'static str, (usize, usize), &'static [(&'static str, &'static str)]);

/// Returns a fixture with the file `Text.txt` open on `text`, from `anchor` to `head` selected.
///
/// # Errors
///
/// Returns why the shell could not be set up or the file could not be opened.
fn selected(text: &str, (anchor, head): (usize, usize)) -> Result<EditorFixture, String> {
    let fixture = EditorFixture::new()?;
    fixture.open("Text.txt", text)?;
    select(&fixture, (anchor, head));
    Ok(fixture)
}

/// Selects from `anchor` to `head` in the text that has the keyboard.
fn select(fixture: &EditorFixture, (anchor, head): (usize, usize)) {
    fixture.run("editor.set-selection", &[("anchor", &anchor.to_string()), ("head", &head.to_string())]);
}

/// Returns why a command failed, or `None` when it did not.
fn reason(outcome: CommandOutcome) -> Option<String> {
    match outcome {
        CommandOutcome::Failed { message } => Some(message),
        CommandOutcome::Completed
        | CommandOutcome::Started { .. }
        | CommandOutcome::Asked { .. }
        | CommandOutcome::NotImplemented { .. }
        | CommandOutcome::Unknown => None,
    }
}

/// Returns the state of the open document at `path`, or null when it is not open.
fn state_of(fixture: &EditorFixture, path: &Path) -> Value {
    let documents = fixture.context.read(|app| StateRegistry::read(app, "shell.documents")).unwrap_or(Value::Null);
    let all = documents.get("documents").and_then(Value::as_array).cloned().unwrap_or_default();
    let found = all.into_iter().find(|document| document.get("path").and_then(Value::as_str) == path.to_str());
    found.and_then(|document| document.get("state").cloned()).unwrap_or(Value::Null)
}

/// Covers TEXTDRAG-020, TEXTDRAG-021, TEXTDRAG-024 and TEXTDRAG-040: the text goes to the place or a copy of it does, is selected there, and one step of
/// undo takes that back.
#[test]
fn move_selection_when_the_place_is_in_the_same_text_should_drop_it_there_in_one_step() {
    let cases = [
        ("moved forward", (0, 4), "8", None, "two one three", (4, 8)),
        ("moved backward to the beginning", (4, 8), "0", Some("false"), "two one three", (0, 4)),
        ("copied", (0, 4), "8", Some("true"), "one two one three", (8, 12)),
    ];
    for (case, selection, offset, copy, expected, expected_selection) in cases {
        // Arrange
        let fixture = selected("one two three", selection).expect("the fixture can be set up");
        let mut arguments = vec![("offset", offset)];
        arguments.extend(copy.map(|value| ("copy", value)));

        // Act
        let outcome = fixture.run(MOVE_SELECTION, &arguments);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "case: {case}");
        assert_eq!((fixture.text().as_str(), fixture.selection()), (expected, expected_selection), "case: {case}");
        fixture.run("edit.undo", &[]);
        assert_eq!(fixture.text(), "one two three", "case: {case}: one step");
    }
}

/// Covers TEXTDRAG-022 and TEXTDRAG-041: what the command cannot do it refuses with a message, and nothing changes.
#[test]
fn move_selection_when_it_cannot_be_done_should_say_why_and_change_nothing() {
    let cases: [RefusedCase; 11] = [
        ("nothing is selected", (2, 2), &[("offset", "5")]),
        ("no place", (0, 4), &[]),
        ("no number", (0, 4), &[("offset", "five")]),
        ("past the end", (0, 4), &[("offset", "14")]),
        ("in the selection", (0, 4), &[("offset", "2")]),
        ("at its edge", (0, 4), &[("offset", "4")]),
        ("a copy into the selection", (0, 4), &[("offset", "2"), ("copy", "true")]),
        ("no answer for copy", (0, 4), &[("offset", "8"), ("copy", "maybe")]),
        ("a pane of an editor that is not split", (0, 4), &[("offset", "8"), ("pane", "upper")]),
        ("a target that is not open", (0, 4), &[("offset", "0"), ("toPath", "Missing.txt")]),
        ("a source that is not open", (0, 4), &[("offset", "8"), ("path", "Missing.txt")]),
    ];
    for (case, selection, arguments) in cases {
        // Arrange
        let fixture = selected("one two three", selection).expect("the fixture can be set up");
        let version = fixture.version();

        // Act
        let outcome = fixture.run(MOVE_SELECTION, arguments);

        // Assert
        assert!(reason(outcome).is_some_and(|message| !message.trim().is_empty()), "case: {case}");
        let expected = (u64::try_from(selection.0).unwrap_or_default(), u64::try_from(selection.1).unwrap_or_default());
        assert_eq!((fixture.version(), fixture.selection()), (version, expected), "case: {case}");
    }
}

/// Covers TEXTDRAG-041: a place inside a character is the beginning of that character.
#[test]
fn move_selection_when_the_offset_is_inside_a_character_should_drop_before_that_character() {
    // Arrange
    let fixture = selected("ab\u{e9}c", (0, 1)).expect("the fixture can be set up");

    // Act
    fixture.run(MOVE_SELECTION, &[("offset", "3")]);

    // Assert
    assert_eq!(fixture.text(), "ba\u{e9}c");
}

/// Covers TEXTDRAG-023: several selections arrive as one text, a line each.
#[test]
fn move_selection_when_several_texts_are_selected_should_drop_them_as_copy_takes_them() {
    // Arrange
    let fixture = selected("one two three\n", (0, 3)).expect("the fixture can be set up");
    fixture.run("edit.insert-caret", &[("anchor", "4"), ("head", "7")]);

    // Act
    fixture.run(MOVE_SELECTION, &[("offset", "14")]);

    // Assert
    assert_eq!(fixture.text(), "  three\none\ntwo");
}

/// Covers TEXTDRAG-020, TEXTDRAG-024 and TEXTDRAG-040: another document gets the text with its own line breaks, and each document has a step of its own.
#[test]
fn move_selection_when_another_document_gets_the_text_should_change_each_in_a_step_of_its_own() {
    for (copy, expected_source, source_after_undo) in [("false", "three", "one\ntwo\nthree"), ("true", "one\ntwo\nthree", "one\ntwo\nthree")] {
        // Arrange
        let fixture = EditorFixture::new().expect("the fixture can be set up");
        let target = fixture.open("Target.txt", "a\r\nb").expect("the target opens");
        let source = fixture.open("Source.txt", "one\ntwo\nthree").expect("the source opens");
        select(&fixture, (0, 8));

        // Act
        let outcome = fixture.run(MOVE_SELECTION, &[("toPath", &target.to_string_lossy()), ("offset", "3"), ("copy", copy)]);

        // Assert
        assert_eq!(outcome, CommandOutcome::Completed, "copy: {copy}");
        let (target_state, source_state) = (state_of(&fixture, &target), state_of(&fixture, &source));
        assert_eq!(target_state["text"], json!("a\r\none\r\ntwo\r\nb"), "copy: {copy}");
        assert_eq!(target_state["selection"], json!({ "anchor": 3, "head": 13 }), "copy: {copy}");
        assert_eq!(source_state["text"], json!(expected_source), "copy: {copy}");
        if copy == "false" {
            fixture.run("edit.undo", &[]);
            assert_eq!(state_of(&fixture, &source)["text"], json!(source_after_undo), "copy: {copy}: the active document's step");
            assert_eq!(state_of(&fixture, &target)["text"], json!("a\r\none\r\ntwo\r\nb"), "copy: {copy}: the other one stays");
        }
    }
}

/// Covers TEXTDRAG-030 and TEXTDRAG-040: the pane that gets the text has the focus and the text selected.
#[test]
fn move_selection_when_a_pane_is_named_should_give_it_the_focus_with_the_text_selected() {
    // Arrange
    let fixture = selected("one two three", (0, 4)).expect("the fixture can be set up");
    fixture.run("window.split-editor", &[]);

    // Act
    let outcome = fixture.run(MOVE_SELECTION, &[("offset", "8"), ("pane", "upper")]);
    let unknown = fixture.run(MOVE_SELECTION, &[("offset", "0"), ("pane", "middle")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert!(reason(unknown).is_some(), "there is no such pane");
    let state = fixture.state();
    assert_eq!((&state["text"], &state["split"]["focusedPane"]), (&json!("two one three"), &json!("upper")));
    assert_eq!(state["selection"], json!({ "anchor": 4, "head": 8 }));
}

/// Covers TEXTDRAG-031 and TEXTDRAG-040: text can be copied out of the peek view, not moved out of it or put into it, and the document has the keyboard then.
#[test]
fn move_selection_when_the_peek_view_has_the_keyboard_should_only_copy_out_of_it() {
    // Arrange
    let (fixture, _service, _target) = peeking_fixture_on(USE).expect("the fixture can be set up");
    run_peek(&fixture);
    select(&fixture, (0, 8));
    let host = fixture.active_path().unwrap_or_default();

    // Act
    let moved = fixture.run(MOVE_SELECTION, &[("toPath", &host), ("offset", "0")]);
    let within = fixture.run(MOVE_SELECTION, &[("offset", "12"), ("copy", "true")]);
    let unchanged = fixture.text();
    let copied = fixture.run(MOVE_SELECTION, &[("toPath", &host), ("offset", "0"), ("copy", "true")]);

    // Assert
    assert!(reason(moved).is_some_and(|message| message.contains("read-only")), "a move would change the peek view");
    assert!(reason(within).is_some_and(|message| message.contains("read-only")), "nothing goes into the peek view");
    assert_eq!(unchanged, USE);
    assert_eq!(copied, CommandOutcome::Completed);
    assert_eq!((fixture.text(), fixture.selection()), (format!("// first{USE}"), (0, 8)));
    assert_eq!(peek(&fixture)["hasKeyboard"], json!(false), "TEXTDRAG-021: the text that got it has the keyboard");
}

/// Covers TEXTDRAG-042: an agent needs no permission for it, but both documents must be in a folder that it may use.
#[test]
fn move_selection_when_an_agent_runs_it_should_keep_to_the_folders_of_the_agent() {
    // Arrange
    let outside = tempfile::tempdir().expect("a folder can be made");
    let vault = outside.path().join("Vault.txt");
    fs::write(&vault, "treasure").expect("the file can be written");
    let fixture = EditorFixture::new().expect("the fixture can be set up");
    fixture.run("file.open-file", &[("path", &vault.to_string_lossy())]);
    select(&fixture, (0, 8));
    let open = fixture.open("Open.txt", "one two").expect("the document opens");
    select(&fixture, (0, 4));
    let folder = open.parent().expect("the file is in a folder").to_path_buf();
    fixture.context.update(|app| AgentFolders::give(app, CONNECTION, vec![FolderPlace::new(folder).follow()]));
    let run_as_agent = |pairs: &[(&str, &str)]| {
        let arguments = pairs.iter().fold(CommandArguments::default(), |all, (name, value)| all.with(*name, *value));
        let run = |agent_app: &mut App| CommandDispatcher::run(CommandId::new(MOVE_SELECTION), &arguments, agent_app);
        fixture.context.update(|app| CommandDispatcher::run_for(app, AGENT, run))
    };
    let (vault_name, open_name) = (vault.to_string_lossy(), open.to_string_lossy());

    // Act
    let taken_out = run_as_agent(&[("path", &vault_name), ("toPath", &open_name), ("offset", "0"), ("copy", "true")]);
    let put_in = run_as_agent(&[("path", &open_name), ("toPath", &vault_name), ("offset", "0"), ("copy", "true")]);
    let within = run_as_agent(&[("path", &open_name), ("offset", "7")]);
    fixture.settle();

    // Assert
    assert!(reason(taken_out).is_some_and(|message| !message.contains("treasure")), "a text that the agent may not read");
    assert!(reason(put_in).is_some(), "a text that the agent may not change");
    assert_eq!(within, CommandOutcome::Completed);
    assert_eq!((state_of(&fixture, &vault)["text"].clone(), state_of(&fixture, &open)["text"].clone()), (json!("treasure"), json!("twoone ")));
}

/// Covers TEXTDRAG-040: the command works with the setting off, and is enabled only while a text is open.
#[test]
fn move_selection_when_the_setting_is_off_should_still_work() {
    // Arrange
    let fixture = EditorFixture::new().expect("the fixture can be set up");
    let is_enabled = |shell: &EditorFixture| shell.context.read(|app| CommandDispatcher::is_enabled(app, CommandId::new(MOVE_SELECTION)));
    let enabled_before = is_enabled(&fixture);
    fixture.open("Text.txt", "one two").expect("the document opens");
    fixture.choose_setting("editor.drag-and-drop-text-editing", json!(false));
    select(&fixture, (0, 4));

    // Act
    let outcome = fixture.run(MOVE_SELECTION, &[("offset", "7")]);

    // Assert
    assert_eq!((enabled_before, is_enabled(&fixture), outcome), (false, true, CommandOutcome::Completed));
    assert_eq!(fixture.text(), "twoone ");
}
