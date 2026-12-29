//! Integration tests for [`TextInTab`]: the texts that the tab of a feature holds, such as those of a merge (MERGEEDITOR-012, MERGEEDITOR-043,
//! MERGEEDITOR-050).

use gpui::Entity;
use rustide_editor_view::{EditorView, TextInTab, TextInTabEditing};
use rustide_text::{ByteOffset, LineIndex, TextEdit, TextEncoding};
use rustide_user_interface::{DocumentView as _, TextStep, UndoDirection};
use rustide_workspace::TextFile;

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
            let version = view.model().map(|model| model.version()).unwrap_or_default();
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
