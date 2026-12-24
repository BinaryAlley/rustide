//! Unit tests for changing the height of an embedded editor.

use std::{fs, path::PathBuf};

use gpui::{CursorStyle, Entity, Styled as _, TestAppContext};
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, StatusMessage};

use crate::{
    EditorView,
    embedded_drag::{EmbeddedEdge, edge_strip},
};

/// Covers PEEK-027: over both edges the pointer says that the height can be changed, as over the divider of a split editor.
#[test]
fn edge_strip_when_called_should_have_the_pointer_that_changes_a_height() {
    for edge in [EmbeddedEdge::Top, EmbeddedEdge::Bottom] {
        // Act
        let mut strip = edge_strip(edge, &Theme::dark().metrics);

        // Assert
        assert_eq!(strip.style().mouse_cursor, Some(CursorStyle::ResizeRow), "{edge:?}");
    }
}

/// Covers PEEK-027: an editor without a text, or without an editor embedded in it, has no height to change and says why.
#[test]
fn set_embedded_rows_when_there_is_no_text_or_no_embedded_editor_should_fail_with_the_reason() {
    // Arrange
    let context = TestAppContext::single();
    let folder = tempfile::tempdir().expect("a folder can be made");
    let path = folder.path().join("Notes.txt");
    fs::write(&path, "one\n").expect("the file can be written");
    let open = |file: PathBuf| {
        let editor = context.update(|app| {
            app.set_global(ActiveTheme(Theme::dark()));
            app.set_global(StatusMessage::default());
            EditorView::open(file, app)
        });
        context.run_until_parked();
        editor
    };
    let (missing, empty) = (open(folder.path().join("Missing.txt")), open(path));

    // Act
    let set = |editor: Entity<EditorView>| context.update(|app| editor.update(app, |view, view_context| view.set_embedded_rows(12, view_context)));
    let (without_text, without_embedded) = (set(missing), set(empty));

    // Assert
    assert!(without_text.as_ref().is_err_and(|message| message.contains("Missing.txt")), "{without_text:?}");
    assert!(without_embedded.as_ref().is_err_and(|message| message.contains("embedded")), "{without_embedded:?}");
}
