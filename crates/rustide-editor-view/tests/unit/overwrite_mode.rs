//! Unit tests for what input methods do while an [`EditorView`] overwrites (OVERWRITE-015 in specs/editor/overwrite-mode.md).

use std::fs;

use gpui::{Context, Entity, EntityInputHandler as _, TestAppContext, Window};
use rustide_editor::TypingMode;
use rustide_theme::Theme;
use rustide_user_interface::{ActiveTheme, StatusMessage};
use tempfile::TempDir;

use crate::EditorView;

/// What an input method does, one step after the other.
type Steps = fn(&mut EditorView, &mut Window, &mut Context<'_, EditorView>);

/// Opens `text` in an editor that is in `mode`.
///
/// # Errors
///
/// Returns why the file could not be written or opened.
fn open(context: &TestAppContext, text: &str, mode: TypingMode) -> Result<(Entity<EditorView>, TempDir), String> {
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    let path = folder.path().join("notes.txt");
    fs::write(&path, text).map_err(|error| error.to_string())?;
    let editor = context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        EditorView::open(path, app)
    });
    context.run_until_parked();
    context.update(|app| editor.update(app, |view, _| view.model_mut().map(|model| model.set_typing_mode(mode))))?;
    Ok((editor, folder))
}

/// Covers OVERWRITE-015: what is composed only pushes the text away; the finished text goes over as many characters as it has, and not over a line break.
#[test]
fn text_input_when_overwriting_should_replace_only_with_the_finished_text() {
    let cases: [(&str, TypingMode, Steps, &str); 6] = [
        ("composing", TypingMode::Overwriting, |view, window, context| view.replace_and_mark_text_in_range(None, "ka", None, window, context), "kaabc\nd"),
        (
            "composing a character",
            TypingMode::Overwriting,
            |view, window, context| view.replace_and_mark_text_in_range(None, "k", None, window, context),
            "kabc\nd",
        ),
        (
            "giving up",
            TypingMode::Overwriting,
            |view, window, context| {
                view.replace_and_mark_text_in_range(None, "ka", None, window, context);
                view.replace_and_mark_text_in_range(None, "", None, window, context);
            },
            "abc\nd",
        ),
        (
            "finishing",
            TypingMode::Overwriting,
            |view, window, context| {
                view.replace_and_mark_text_in_range(None, "kana", None, window, context);
                view.replace_text_in_range(None, "\u{304b}\u{306a}", window, context);
            },
            "\u{304b}\u{306a}c\nd",
        ),
        (
            "finishing with more than the line has",
            TypingMode::Overwriting,
            |view, window, context| {
                view.replace_and_mark_text_in_range(None, "k", None, window, context);
                view.replace_text_in_range(None, "longer", window, context);
            },
            "longer\nd",
        ),
        (
            "finishing while inserting",
            TypingMode::Inserting,
            |view, window, context| {
                view.replace_and_mark_text_in_range(None, "k", None, window, context);
                view.replace_text_in_range(None, "xy", window, context);
            },
            "xyabc\nd",
        ),
    ];
    for (case, mode, steps, expected) in cases {
        // Arrange
        let mut context = TestAppContext::single();
        let (editor, _folder) = open(&context, "abc\nd", mode).expect("the file opens");
        let window = context.add_empty_window();

        // Act
        window.update(|window, app| editor.update(app, |view, view_context| steps(view, window, view_context)));

        // Assert
        let (text, mode_after) = editor.read_with(window, |view, _| {
            let model = view.model().expect("the text is open");
            (model.snapshot().to_text(), model.typing_mode())
        });
        assert_eq!((text.as_str(), mode_after), (expected, mode), "{case}");
    }
}
