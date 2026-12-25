//! Unit tests for what input methods do while an [`EditorView`] overwrites (OVERWRITE-015 in specs/editor/overwrite-mode.md).

use std::fs;

use gpui::{Context, Entity, EntityInputHandler as _, TestAppContext, Window};
use rustide_editor::{Selection, Selections, TypingMode};
use rustide_text::ByteOffset;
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

/// Composes each of `texts` in the place of the one before it, as an input method does while keys are pressed.
fn compose(view: &mut EditorView, texts: &[&str], window: &mut Window, context: &mut Context<'_, EditorView>) {
    for text in texts {
        view.replace_and_mark_text_in_range(None, text, None, window, context);
    }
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

/// Covers OVERWRITE-015: with several carets, what is composed can grow and be given up without a loss of the text around it.
#[test]
fn text_input_when_composing_at_several_carets_should_lose_nothing_of_the_text() {
    for mode in [TypingMode::Inserting, TypingMode::Overwriting] {
        // Arrange
        let mut context = TestAppContext::single();
        let (editor, _folder) = open(&context, "abcdef", mode).expect("the file opens");
        context
            .update(|app| {
                editor.update(app, |view, _| {
                    view.model_mut().map(|model| {
                        model.set_selection(Selection::caret(ByteOffset::new(0)));
                        model.add_selection(Selection::caret(ByteOffset::new(3)));
                    })
                })
            })
            .expect("the text is open");
        let window = context.add_empty_window();

        // Act
        window.update(|window, app| {
            editor.update(app, |view, view_context| {
                view.replace_and_mark_text_in_range(None, "k", None, window, view_context);
                view.replace_and_mark_text_in_range(None, "kk", None, window, view_context);
            });
        });

        // Assert
        let text = editor.read_with(window, |view, _| view.model().map(|model| model.snapshot().to_text())).unwrap_or_default();
        assert_eq!(text.replace('k', ""), "abcdef", "{mode:?}: {text}");
    }
}

/// Covers OVERWRITE-011, OVERWRITE-015 and EDITOR-131: on a new line, what is composed keeps the indentation at which the caret stands.
#[test]
fn text_input_when_composing_at_the_indentation_of_an_empty_line_should_keep_the_indentation() {
    for mode in [TypingMode::Inserting, TypingMode::Overwriting] {
        // Arrange
        let mut context = TestAppContext::single();
        let (editor, _folder) = open(&context, "    abc\n", mode).expect("the file opens");
        context
            .update(|app| {
                editor.update(app, |view, _| {
                    let model = view.model_mut()?;
                    model.set_selection(Selection::caret(ByteOffset::new(7)));
                    model.insert_newline().map_err(|error| error.to_string())
                })
            })
            .expect("a new line begins");
        let window = context.add_empty_window();

        // Act
        window.update(|window, app| {
            editor.update(app, |view, view_context| {
                view.replace_and_mark_text_in_range(None, "k", None, window, view_context);
                view.replace_and_mark_text_in_range(None, "ka", None, window, view_context);
                view.replace_text_in_range(None, "\u{304b}", window, view_context);
            });
        });

        // Assert
        let text = editor.read_with(window, |view, _| view.model().map(|model| model.snapshot().to_text())).unwrap_or_default();
        assert_eq!(text, "    abc\n    \u{304b}\n", "{mode:?}");
    }
}

/// Covers OVERWRITE-011 and OVERWRITE-015: what is composed at several carets is one text for all of them, which is replaced at each until it is finished.
#[test]
fn text_input_when_composing_at_several_carets_should_change_the_text_at_each() {
    let steps: [(&str, TypingMode, [usize; 2], Steps, &str); 6] = [
        ("growing", TypingMode::Inserting, [0, 3], |view, window, context| compose(view, &["k", "ka"], window, context), "kaabckadef"),
        ("giving up", TypingMode::Overwriting, [0, 3], |view, window, context| compose(view, &["ka", "k", ""], window, context), "abcdef"),
        (
            "selecting a part of it",
            TypingMode::Inserting,
            [0, 3],
            |view, window, context| {
                view.replace_and_mark_text_in_range(None, "ka", Some(1..2), window, context);
                view.unmark_text(window, context);
                view.replace_text_in_range(None, "x", window, context);
            },
            "kxabckxdef",
        ),
        (
            "finishing while inserting",
            TypingMode::Inserting,
            [0, 3],
            |view, window, context| {
                compose(view, &["k", "ka"], window, context);
                view.replace_text_in_range(None, "\u{304b}", window, context);
            },
            "\u{304b}abc\u{304b}def",
        ),
        (
            "finishing while overwriting",
            TypingMode::Overwriting,
            [0, 3],
            |view, window, context| {
                compose(view, &["k", "ka"], window, context);
                view.replace_text_in_range(None, "\u{304b}", window, context);
            },
            "\u{304b}bc\u{304b}ef",
        ),
        (
            "finishing with more than there is up to the next caret",
            TypingMode::Overwriting,
            [0, 1],
            |view, window, context| {
                compose(view, &["k"], window, context);
                view.replace_text_in_range(None, "xy", window, context);
            },
            "xyxydef",
        ),
    ];
    for (case, mode, carets, work, expected) in steps {
        // Arrange
        let mut context = TestAppContext::single();
        let (editor, _folder) = open(&context, "abcdef", mode).expect("the file opens");
        let selections = Selections::from_selections(carets.map(|offset| Selection::caret(ByteOffset::new(offset))), 1);
        context.update(|app| editor.update(app, |view, _| view.model_mut().map(|model| model.set_selections(&selections)))).expect("the text is open");
        let window = context.add_empty_window();

        // Act
        window.update(|window, app| editor.update(app, |view, view_context| work(view, window, view_context)));

        // Assert
        let text = editor.read_with(window, |view, _| view.model().map(|model| model.snapshot().to_text())).unwrap_or_default();
        assert_eq!(text, expected, "{case}");
    }
}
