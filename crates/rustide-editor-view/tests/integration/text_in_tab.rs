//! Integration tests for [`TextInTab`]: the texts that the tab of a feature holds, such as those of a merge (MERGEEDITOR-012, MERGEEDITOR-043,
//! MERGEEDITOR-050).

use std::{path::Path, rc::Rc};

use gpui::{Entity, Modifiers};
use rustide_commands::{CommandArguments, CommandId};
use rustide_editor::RowRooms;
use rustide_editor_view::{EditorView, TextBar, TextInTab, TextInTabEditing, register_text_bar};
use rustide_text::{ByteOffset, LineIndex, TextEdit, TextEncoding};
use rustide_user_interface::{DocumentView as _, TextStep, UndoDirection};
use rustide_workspace::TextFile;
use serde_json::json;

use crate::editor_fixture::EditorFixture;

/// Creates an editor of `text` that can be edited as `editing` says.
///
/// # Errors
///
/// Returns why there is none.
fn create(fixture: &EditorFixture, text: &str, editing: TextInTabEditing) -> Result<Entity<EditorView>, String> {
    let path = fixture.file("Sample.cs", "the file itself\n")?;
    let shown = TextFile { text: text.to_owned(), encoding: TextEncoding::Utf8, line_ending: None };
    Ok(fixture.context.update(|app| TextInTab { path, text: shown, destination: None, editing }.create(app)))
}

/// Puts `text` at the start of `editor`, as the step called `name`.
///
/// # Errors
///
/// Returns why the editor refused it.
fn insert(fixture: &EditorFixture, editor: &Entity<EditorView>, text: &str, name: &'static str) -> Result<(), String> {
    fixture.context.update(|app| {
        editor.update(app, |view, context| {
            let version = view.model().map_or_default(rustide_editor::EditorModel::version);
            let edits = vec![TextEdit::new(ByteOffset::new(0)..ByteOffset::new(0), text.to_owned())];
            view.change_text(TextStep { name: name.into(), version, edits }, context).map(drop)
        })
    })
}

/// Returns the text of `editor`.
fn text_of(fixture: &EditorFixture, editor: &Entity<EditorView>) -> Option<String> {
    fixture.context.read(|app| editor.read(app).text_snapshot().map(|text| text.to_text()))
}

/// Covers MERGEEDITOR-012: only a text that may be edited changes, and the file on disk is that of nobody here.
#[test]
fn change_text_when_a_tab_holds_the_text_should_follow_what_the_tab_allows() {
    for (editing, expected) in [(TextInTabEditing::Allowed, "new one\n"), (TextInTabEditing::ReadOnly, "one\n")] {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let editor = create(&fixture, "one\n", editing).expect("the editor is created");

        // Act
        let inserted = insert(&fixture, &editor, "new ", "Take Incoming");

        // Assert
        assert_eq!(inserted.is_ok(), editing == TextInTabEditing::Allowed, "{editing:?}: {inserted:?}");
        assert_eq!(text_of(&fixture, &editor).as_deref(), Some(expected), "{editing:?}");
    }
}

/// Covers MERGEEDITOR-043: what changes after a typing run was ended is a step of its own.
#[test]
fn end_typing_run_when_text_changes_afterwards_should_begin_a_step() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let editor = create(&fixture, "one\n", TextInTabEditing::Allowed).expect("the editor is created");
    insert(&fixture, &editor, "b", "Typing").expect("the text can be edited");

    // Act
    fixture.context.update(|app| editor.update(app, |view, _| view.end_typing_run()));
    insert(&fixture, &editor, "a", "Typing").expect("the text can be edited");

    // Assert
    assert_eq!(fixture.context.read(|app| editor.read(app).step_count(UndoDirection::Undo)), 2);
}

/// Covers MERGEEDITOR-026 and MERGEEDITOR-054: room above a line moves it down, and a place in the room belongs to the line above it.
#[test]
fn set_row_rooms_when_there_is_room_above_a_line_should_move_it_down() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let editor = create(&fixture, "one\ntwo\nthree\n", TextInTabEditing::ReadOnly).expect("the editor is created");
    let line_at = |depth: f32| {
        fixture.context.update(|app| editor.update(app, |view, context| view.put_caret_at_depth(depth, context)));
        fixture.context.read(|app| editor.read(app).caret_position()).map(|position| position.line.get())
    };
    let depth = || fixture.context.read(|app| editor.read(app).caret_depth()).unwrap_or_default();
    fixture.context.update(|app| editor.update(app, |view, context| view.put_caret_on_line(LineIndex::new(1), context)));
    let before = depth();

    // Act
    let rooms = RowRooms::new([(LineIndex::new(1), 2)]);
    fixture.context.update(|app| editor.update(app, |view, context| view.set_row_rooms(rooms, context)));
    let after = depth();
    let lines = [0.5, 1.5, 2.5, 3.5, 4.5].map(line_at);

    // Assert
    assert!((after - before - 2.0).abs() < f32::EPSILON, "{before}, {after}");
    assert_eq!(lines, [Some(0), Some(0), Some(0), Some(1), Some(2)]);
}

/// Covers MERGEEDITOR-054: another text takes over the place, and has the same one then.
#[test]
fn take_view_place_when_it_is_that_of_another_text_should_be_the_same() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let one = create(&fixture, "one\ntwo\n", TextInTabEditing::ReadOnly).expect("the editor is created");
    let other = create(&fixture, "three\nfour\n", TextInTabEditing::Allowed).expect("the editor is created");
    let place_of = |editor: &Entity<EditorView>| fixture.context.read(|app| editor.read(app).view_place());
    let place = place_of(&one).expect("the text is there");

    // Act
    fixture.context.update(|app| other.update(app, |view, context| view.take_view_place(place, context)));

    // Assert
    assert_eq!(place_of(&other), Some(place));
}

/// Returns a bar for files called `Sample.cs`, whose link selects the whole text.
fn sample_bar(path: &Path) -> Option<TextBar> {
    path.ends_with("Sample.cs").then(|| TextBar {
        name: "sample",
        sentence: "Something is to be said.".into(),
        link: "Select it".into(),
        link_command: (CommandId::new("edit.select-all"), CommandArguments::default()),
        close_command: (CommandId::new("edit.select-all"), CommandArguments::default().with("file", "Sample.cs")),
    })
}

/// Covers MERGEEDITOR-005: a document has the bars that a feature has for its file, and the link runs its command.
#[test]
fn register_text_bar_when_a_file_has_one_should_show_it_and_run_its_link() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    fixture.context.update(|app| register_text_bar(app, Rc::new(|path, _| sample_bar(path))));
    fixture.open("Other.cs", "other\n").expect("the file opens");
    let without = fixture.state()["bars"].clone();
    fixture.open("Sample.cs", "one\n").expect("the file opens");
    let mut window = fixture.open_window();
    window.run_until_parked();
    let before = fixture.selection();

    // Act
    let link = window.debug_bounds("text-bar-sample-link").expect("the bar is drawn");
    window.simulate_click(link.center(), Modifiers::none());
    window.run_until_parked();

    // Assert
    let bars = fixture.state()["bars"].clone();
    assert_eq!(without, json!([]));
    assert_eq!((&bars[0]["name"], &bars[0]["link"]), (&json!("sample"), &json!("Select it")));
    assert_eq!(bars[0]["closeRuns"], json!({ "command": "edit.select-all", "arguments": { "file": "Sample.cs" } }));
    assert_ne!(fixture.selection(), before, "the link has run its command");
}

/// Covers MERGEEDITOR-050: the caret goes to the start of the line, and to the last line when there are not so many.
#[test]
fn show_line_when_called_should_put_the_caret_there() {
    for (line, expected) in [(2, 2), (100, 3)] {
        // Arrange
        let fixture = EditorFixture::new().expect("the shell can be set up");
        let editor = create(&fixture, "one\ntwo\nthree\n", TextInTabEditing::ReadOnly).expect("the editor is created");

        // Act
        fixture.context.update(|app| editor.update(app, |view, context| view.show_line(LineIndex::new(line), context)));

        // Assert
        let caret = fixture.context.read(|app| editor.read(app).caret_position());
        assert_eq!(caret.map(|position| position.line), Some(LineIndex::new(expected)), "line: {line}");
    }
}
