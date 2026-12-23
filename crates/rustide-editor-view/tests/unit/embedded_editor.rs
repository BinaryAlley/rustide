//! Unit tests for the editors embedded in an [`EditorView`]: what a feature gets that embeds one, and taking the followed text over anew when its change
//! cannot be followed.

use std::fs;

use gpui::{Entity, TestAppContext};
use rustide_editor::{Selection, ZoomLevel};
use rustide_text::{ByteOffset, LineIndex, TextEdit, TextVersion};
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, FileAccess, StatusMessage};
use rustide_workspace::SourcePosition;
use tempfile::TempDir;

use crate::{EditorView, EmbeddedEditor};

/// The text of the file that the tests open.
const TEXT: &str = "one\ntwo\n";

/// Opens a file with [`TEXT`] in an editor and embeds an editor on the same file in it, which follows the text of the first. Returns the host, the editor
/// inside and the folder of the file.
///
/// # Errors
///
/// Returns why the file could not be written.
fn following(context: &TestAppContext) -> Result<(Entity<EditorView>, Entity<EditorView>, TempDir), String> {
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    let path = folder.path().join("Notes.txt");
    fs::write(&path, TEXT).map_err(|error| error.to_string())?;
    let host = context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        EditorView::open(path.clone(), app)
    });
    context.run_until_parked();
    let inside = context.update(|app| {
        let access = FileAccess::now(app);
        host.update(app, |view, host_context| view.open_embedded(path, SourcePosition { line: 1, column: Some(1) }, access, host_context))
    });
    context.run_until_parked();
    Ok((host, inside, folder))
}

/// Returns the text that `editor` shows.
fn text_of(context: &TestAppContext, editor: &Entity<EditorView>) -> Option<String> {
    context.read(|app| editor.read(app).model().map(|model| model.snapshot().to_text()))
}

/// Puts `text` at `offset` into the text of `editor`, and lets those who follow it hear of it.
///
/// # Errors
///
/// Returns why the text could not be changed.
fn insert(context: &TestAppContext, editor: &Entity<EditorView>, offset: usize, text: &str) -> Result<(), String> {
    let place = ByteOffset::new(offset);
    let changed = context.update(|app| {
        editor.update(app, |view, view_context| {
            let step = view.model_mut()?.change_text(vec![TextEdit::new(place..place, text)], "Typing").map_err(|error| error.to_string())?;
            view_context.notify();
            Ok::<_, String>(step)
        })
    });
    context.run_until_parked();
    changed.map(drop)
}

/// Returns what `editor` has beside its text: the zoom, the selections and whether outlining is on.
fn beside_text(context: &TestAppContext, editor: &Entity<EditorView>) -> Option<(ZoomLevel, Vec<Selection>, bool)> {
    context.read(|app| {
        let model = editor.read(app).model()?;
        Some((model.zoom(), model.selections().all().collect(), model.settings().should_show_outlining))
    })
}

/// Covers PEEK-018: what a feature gets for an editor that it embeds, without Peek Definition.
#[test]
fn embed_when_a_feature_embeds_an_editor_should_give_it_room_below_the_line_and_the_keyboard_until_it_is_removed() {
    // Arrange
    let context = TestAppContext::single();
    let (host, inside, _folder) = following(&context).expect("the file can be written");
    let embedded = EmbeddedEditor { editor: inside.clone(), line: LineIndex::new(1), height: 100.0, strip: None };

    // Act
    let shown = context.update(|app| host.update(app, |view, host_context| view.embed(embedded, host_context)));
    let place = context.read(|app| host.read(app).embedded_place());
    let at_first = context.read(|app| (host.read(app).has_keyboard_inside(), host.read(app).embedded().map(|found| found.editor == inside)));
    context.update(|app| host.update(app, |view, host_context| view.set_keyboard_inside(false, host_context)));
    let after_giving_back = context.read(|app| host.read(app).has_keyboard_inside());
    let removed = context.update(|app| host.update(app, EditorView::remove_embedded));
    let left = context.read(|app| (host.read(app).embedded_place(), host.read(app).embedded().is_some()));

    // Assert
    assert_eq!(shown, Ok(()));
    assert_eq!(place.map(|(line, _)| line), Some(LineIndex::new(1)), "the room is below the line that the feature named");
    assert!(place.is_some_and(|(_, rows)| rows > 0), "whole rows hold the height: {place:?}");
    assert_eq!(at_first, (true, Some(true)), "the editor inside has the keyboard from the moment it is embedded");
    assert!(!after_giving_back);
    assert!(removed.is_some_and(|taken| taken.editor == inside), "the feature gets its editor back");
    assert_eq!(left, (None, false), "the rows have their places back");
}

#[test]
fn follow_source_change_when_the_document_changes_should_bring_the_text_up_to_it() {
    // Arrange
    let context = TestAppContext::single();
    let (host, inside, _folder) = following(&context).expect("the file can be written");
    let at_first = text_of(&context, &inside);

    // Act
    let changed = insert(&context, &host, 0, "zero\n");

    // Assert
    assert_eq!(changed, Ok(()));
    assert_eq!(at_first.as_deref(), Some(TEXT));
    assert_eq!(text_of(&context, &inside).as_deref(), Some("zero\none\ntwo\n"));
    assert!(context.read(|app| inside.read(app).follows_document()));
}

#[test]
fn follow_source_change_when_the_version_it_knows_is_not_one_of_the_document_should_take_the_whole_text_over_anew() {
    // Arrange
    let context = TestAppContext::single();
    let (host, inside, _folder) = following(&context).expect("the file can be written");
    context.update(|app| {
        inside.update(app, |view, _| {
            if let Some(followed) = view.embedding.inside.as_mut().and_then(|inside_host| inside_host.followed.as_mut()) {
                followed.version = TextVersion::new(u64::MAX);
            }
        });
    });

    // Act
    let changed = insert(&context, &host, 0, "zero\n");
    let after_first = text_of(&context, &inside);
    let changed_again = insert(&context, &host, 0, "less\n");

    // Assert
    assert_eq!((changed, changed_again), (Ok(()), Ok(())));
    assert_eq!(after_first.as_deref(), Some("zero\none\ntwo\n"));
    assert_eq!(text_of(&context, &inside), text_of(&context, &host), "it follows the document from the text it took over");
}

#[test]
fn follow_source_change_when_the_change_does_not_fit_its_text_should_take_the_whole_text_over_anew() {
    // Arrange
    let context = TestAppContext::single();
    let (host, inside, _folder) = following(&context).expect("the file can be written");
    let emptied = context.update(|app| {
        inside.update(app, |view, _| {
            let whole = ByteOffset::new(0)..ByteOffset::new(TEXT.len());
            view.model_mut()?.change_text(vec![TextEdit::new(whole, "")], "Typing").map_err(|error| error.to_string())
        })
    });
    let before = text_of(&context, &inside);

    // Act
    let changed = insert(&context, &host, TEXT.len(), "three\n");

    // Assert
    assert!(emptied.is_ok(), "{emptied:?}");
    assert_eq!(changed, Ok(()));
    assert_eq!(before.as_deref(), Some(""));
    assert_eq!(text_of(&context, &inside).as_deref(), Some("one\ntwo\nthree\n"));
}

/// Covers PEEK-006: an editor inside whose text is put in place anew keeps what it has beside its text.
#[test]
fn follow_when_the_whole_text_is_taken_over_anew_should_keep_the_zoom_the_selections_and_that_outlining_is_stopped() {
    // Arrange
    let context = TestAppContext::single();
    let (host, inside, _folder) = following(&context).expect("the file can be written");
    let arranged = context.update(|app| {
        inside.update(app, |view, _| {
            let model = view.model_mut()?;
            model.set_zoom(ZoomLevel::NORMAL.zoomed_in());
            model.set_selection(Selection::new(ByteOffset::new(0), ByteOffset::new(3)));
            model.add_selection(Selection::new(ByteOffset::new(4), ByteOffset::new(7)));
            model.stop_outlining();
            if let Some(followed) = view.embedding.inside.as_mut().and_then(|inside_host| inside_host.followed.as_mut()) {
                followed.version = TextVersion::new(u64::MAX);
            }
            Ok::<_, String>(())
        })
    });
    let before = beside_text(&context, &inside);

    // Act
    let changed = insert(&context, &host, TEXT.len(), "three\n");

    // Assert
    assert_eq!((arranged, changed), (Ok(()), Ok(())));
    assert_eq!(text_of(&context, &inside).as_deref(), Some("one\ntwo\nthree\n"), "the whole text was taken over anew");
    let both = vec![Selection::new(ByteOffset::new(0), ByteOffset::new(3)), Selection::new(ByteOffset::new(4), ByteOffset::new(7))];
    assert_eq!(before, Some((ZoomLevel::NORMAL.zoomed_in(), both, false)));
    assert_eq!(beside_text(&context, &inside), before);
}

/// Covers PEEK-006 and PEEK-007: the text of an editor inside is never edited there, so bringing it up to the document's leaves nothing to undo in it,
/// however often the document changes.
#[test]
fn follow_source_change_when_the_document_changes_again_and_again_should_record_no_step_in_the_editor_inside() {
    // Arrange
    let context = TestAppContext::single();
    let (host, inside, _folder) = following(&context).expect("the file can be written");

    // Act
    let changed: Vec<Result<(), String>> = (0..3).map(|_| insert(&context, &host, 0, "zero\n")).collect();

    // Assert
    assert_eq!(changed, [Ok(()), Ok(()), Ok(())]);
    assert_eq!(text_of(&context, &inside).as_deref(), Some("zero\nzero\nzero\none\ntwo\n"), "the editor inside followed every change");
    let steps = context.read(|app| inside.read(app).model().map(|model| (model.undo_step_count(), model.redo_step_count())));
    assert_eq!(steps, Some((0, 0)), "nothing of what it followed is kept as a step to undo");
}
