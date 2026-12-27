//! Integration tests for [`TextWithNotes`]: a text with notes beside its lines, held by the tab of a feature (GITLINK-040, GITLINK-041, GITLINK-044).

use std::path::{Path, PathBuf};

use gpui::{
    AnyView, App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement, ParentElement as _, Render, SharedString, Styled as _, Task, Window,
    div,
};
use rustide_commands::CommandOutcome;
use rustide_editor_view::{EditorView, MarginNote, TextWithNotes};
use rustide_text::TextEncoding;
use rustide_user_interface::{DocumentEntry, DocumentView};
use rustide_workspace::TextFile;
use serde_json::Value;

use crate::{comparison_document::status, editor_fixture::EditorFixture};

/// A tab that holds an editor with notes.
struct Holder {
    /// The editor.
    editor: Entity<EditorView>,
    /// What the document well keeps the tab as.
    path: PathBuf,
}

impl Focusable for Holder {
    fn focus_handle(&self, app: &App) -> FocusHandle {
        self.editor.focus_handle(app)
    }
}

impl Render for Holder {
    fn render(&mut self, _: &mut Window, _: &mut Context<'_, Self>) -> impl IntoElement {
        div().size_full().child(self.editor.clone())
    }
}

impl DocumentView for Holder {
    fn title(&self) -> SharedString {
        "Held".into()
    }

    fn path(&self) -> &Path {
        &self.path
    }

    fn is_file_document(&self) -> bool {
        false
    }

    fn is_dirty(&self) -> bool {
        false
    }

    fn save(&mut self, _: &mut Context<'_, Self>) -> Task<Result<(), String>> {
        Task::ready(Ok(()))
    }

    fn state(&self, _: &App) -> Value {
        Value::Null
    }

    fn held_view(&self, _: &App) -> Option<AnyView> {
        Some(self.editor.clone().into())
    }
}

/// Returns `text` as a file has it.
fn file_of(text: &str) -> TextFile {
    TextFile { text: text.to_owned(), encoding: TextEncoding::Utf8, line_ending: None }
}

/// Opens a tab that holds an editor of `text` with a margin for notes.
///
/// # Errors
///
/// Returns why there is none.
fn hold(fixture: &EditorFixture, text: &str) -> Result<Entity<EditorView>, String> {
    let path = fixture.file("Sample.cs", "the file itself\n")?;
    let editor = fixture.context.update(|app| {
        let editor = TextWithNotes { path, text: file_of(text), destination: None }.create(app);
        let held = editor.clone();
        let holder = app.new(|_| Holder { editor: held, path: "held:1".into() });
        let entry = DocumentEntry::new(&holder, app);
        fixture.documents.update(app, |well, context| well.open(entry, context));
        editor
    });
    fixture.wait_for_structure();
    Ok(editor)
}

/// Returns the text of `editor` and the line of its caret, from 0.
fn text_and_caret(fixture: &EditorFixture, editor: &Entity<EditorView>) -> Option<(String, usize)> {
    fixture.context.read(|app| editor.read(app).model().map(|model| (model.snapshot().to_text(), model.caret_line().get())))
}

/// Covers GITLINK-041: nobody can change the text, and the status bar says what to do instead.
#[test]
fn type_text_when_the_text_has_notes_should_change_nothing_and_say_why() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let editor = hold(&fixture, "one\ntwo\n").expect("the editor is created");

    // Act
    fixture.type_text("x");

    // Assert
    assert_eq!(text_and_caret(&fixture, &editor), Some(("one\ntwo\n".to_owned(), 0)));
    let said = status(&fixture);
    assert!(said.contains("Sample.cs") && said.contains("Open the file to edit it"), "{said}");
}

/// Covers GITLINK-041: commands that move act on the text in the active tab.
#[test]
fn go_to_line_when_the_tab_is_active_should_move_in_its_text() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let editor = hold(&fixture, "one\ntwo\nthree\n").expect("the editor is created");

    // Act
    let outcome = fixture.run("edit.go-to-line", &[("line", "3")]);

    // Assert
    assert_eq!(outcome, CommandOutcome::Completed);
    assert_eq!(text_and_caret(&fixture, &editor).map(|(_, line)| line), Some(2));
}

/// Covers GITLINK-044: a feature learns which lines are in view, and hands its notes in while the editor is drawn, also in a very long text.
#[test]
fn set_margin_notes_when_the_text_is_very_long_should_draw_them_beside_the_lines_in_view() {
    // Arrange
    let mut fixture = EditorFixture::new().expect("the shell can be set up");
    let editor = hold(&fixture, &"line\n".repeat(100_000)).expect("the editor is created");
    let mut window = fixture.open_window();
    assert_eq!(fixture.run("edit.go-to-line", &[("line", "50000")]), CommandOutcome::Completed);
    fixture.wait_for_structure();
    let note = |line| MarginNote {
        lines: line..line + 1,
        link: "a1b2c3d4".into(),
        text: "A name that is much longer than the margin is wide".into(),
        end: "2026-01-02".into(),
    };

    // Act
    window.update(|_, app| editor.update(app, |view, context| view.set_margin_notes((0..100_000).map(note).collect(), context)));
    window.run_until_parked();

    // Assert
    let shown = fixture.context.read(|app| editor.read(app).shown_lines());
    assert!(shown.contains(&49_999) && shown.len() < 1_000, "{shown:?}");
}

/// Covers GITLINK-041: another text takes the place of the one that is there, and the caret stays in its line.
#[test]
fn take_text_with_notes_when_the_text_has_changed_should_show_it_with_the_caret_in_its_line() {
    // Arrange
    let fixture = EditorFixture::new().expect("the shell can be set up");
    let editor = hold(&fixture, "one\ntwo\nthree\n").expect("the editor is created");
    assert_eq!(fixture.run("edit.go-to-line", &[("line", "2")]), CommandOutcome::Completed);

    // Act
    fixture.context.update(|app| editor.update(app, |view, context| view.take_text_with_notes(file_of("one\n2\n"), context)));
    fixture.wait_for_structure();

    // Assert
    assert_eq!(text_and_caret(&fixture, &editor), Some(("one\n2\n".to_owned(), 1)));
}
