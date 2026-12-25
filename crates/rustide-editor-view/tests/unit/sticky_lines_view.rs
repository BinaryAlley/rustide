//! Unit tests for the text of the sticky lines and its colors (specs/editor/sticky-scroll.md, specs/editor/brackets.md).

use std::{fs, ops::Range, sync::Arc};

use gpui::{Entity, TestAppContext};
use rustide_editor::{BraceStructureProvider, ZoomLevel};
use rustide_syntax::{Classification, fixtures::FakeClassifier};
use rustide_theme::{Theme, ThemeColor};
use rustide_user_interface::{ActiveTheme, SettingsRegistry, StatusMessage};

use crate::{
    EditorView, LanguageSupport,
    editor_frame::{EditorFrame, Viewport},
    editor_geometry::{EditorGeometry, InheritanceMarginPlace},
    followed_settings::BRACE_PAIR_COLORIZATION,
    register_language,
    sticky_settings::STICKY_SCROLL,
};

/// Columns with the number of their line, and the color of their text.
type Colored = (usize, Range<usize>, ThemeColor);

/// Opens a C# file with a class on line 1 and a method of 50 lines on line 2, each with its opening brace in the same line, and with sticky lines and colors
/// of brackets switched on.
///
/// # Errors
///
/// Returns why the file could not be written.
fn open(context: &TestAppContext) -> Result<Entity<EditorView>, String> {
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    let path = folder.path().join("Shelf.cs");
    fs::write(&path, format!("class Shelf {{\n    void Fill() {{\n{}    }}\n}}\n", "        Step();\n".repeat(50))).map_err(|error| error.to_string())?;
    let classifier = FakeClassifier::default();
    for bracket in ["(", ")", "{", "}"] {
        classifier.classify_word(bracket, Classification::PUNCTUATION);
    }
    let editor = context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        let support = LanguageSupport {
            can_handle: |_| true,
            structure_provider: Some(Arc::new(BraceStructureProvider)),
            line_comment: None,
            classifier: Some(Arc::new(classifier)),
            language_service: None,
            indentation_provider: None,
            bracket_pairs: None,
            opening_brace_style: None,
            new_file_contents: None,
        };
        register_language(app, support);
        EditorView::open(path, app)
    });
    context.run_until_parked();
    context.update(|app| {
        SettingsRegistry::set(app, &BRACE_PAIR_COLORIZATION, true);
        SettingsRegistry::set(app, &STICKY_SCROLL, true);
    });
    context.run_until_parked();
    Ok(editor)
}

/// Returns the colors of lines 1 and 2 on their own rows, at the top of the text, and those of the sticky lines when the text is scrolled 20 rows down, each
/// from left to right.
fn colors_in_both_places(editor: &Entity<EditorView>, context: &mut TestAppContext) -> (Vec<Colored>, Vec<Colored>) {
    editor.update(context, |view, _| {
        view.scroll_to(20.0, 0.0);
        let Some(model) = view.model() else { return (Vec::new(), Vec::new()) };
        let theme = Theme::dark();
        let geometry = EditorGeometry::new(&theme.metrics, model.settings(), ZoomLevel::NORMAL, 7.0, 54, InheritanceMarginPlace::Hidden);
        let at_the_top = Viewport { scroll_top: 0.0, scroll_left: 0.0, width: 800.0, height: 200.0 };
        let frame = EditorFrame::build(model, &geometry, at_the_top);
        let mut on_own_rows = view.text_colors(model, &frame, (&geometry, at_the_top), &theme.colors);
        on_own_rows.retain(|(line, ..)| *line <= 2);
        let scrolled = Viewport { scroll_top: 20.0, ..at_the_top };
        let sticky = view.sticky_frame(model, (&geometry, scrolled), &theme.colors).map_or_else(Vec::new, |(_, colored)| colored);
        (on_own_rows, sticky)
    })
}

/// Covers BRACKET-024 and STICKY-010: the brackets of a sticky line have the colors of their levels, as on the line's own row.
#[test]
fn sticky_frame_when_brackets_are_colored_should_give_them_the_colors_of_their_own_rows() {
    // Arrange
    let mut context = TestAppContext::single();
    let editor = open(&context).expect("the file opens");

    // Act
    let (on_own_rows, sticky) = colors_in_both_places(&editor, &mut context);

    // Assert
    let [outer, inner, ..] = Theme::dark().colors.bracket_levels;
    assert_eq!(on_own_rows, [(1, 12..13, outer), (2, 13..14, inner), (2, 14..15, inner), (2, 16..17, inner)]);
    assert_eq!(sticky, on_own_rows);
}
