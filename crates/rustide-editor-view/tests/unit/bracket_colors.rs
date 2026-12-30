//! Unit tests for the colors of brackets by their level: which columns of a frame have which, and the setting (specs/editor/brackets.md).

use std::{fs, ops::Range, sync::Arc};

use gpui::{Entity, TestAppContext};
use rustide_commands::CommandArguments;
use rustide_editor::{EditorModel, EditorSettings, InvisibleCharacters, Selection, StructureKind, StructureRegion, TextMarks, ZoomLevel};
use rustide_syntax::{Classification, ClassificationUpdate, ClassifiedSpan, fixtures::FakeClassifier};
use rustide_text::{ByteOffset, LineEnding, LineIndex};
use rustide_theme::{Theme, ThemeColor};
use rustide_user_interface::{ActiveTheme, SettingsRegistry, StatusMessage, TextMarkKind};

use super::colored_columns;
use crate::{
    EditorView, LanguageSupport,
    editor_commands::{EditAction, EditorAction},
    editor_frame::{EditorFrame, Viewport},
    editor_geometry::{EditorGeometry, InheritanceMarginPlace},
    followed_settings::BRACE_PAIR_COLORIZATION,
    register_language,
};

/// Columns of a line, and which of the theme's colors their text has.
type Colored = (usize, Range<usize>, usize);

/// Returns a document with `text`, whose brackets have the color of punctuation.
fn document(text: &str) -> EditorModel {
    let mut model = EditorModel::new(text, LineEnding::LineFeed, EditorSettings::default());
    let brackets = text.match_indices(['(', ')', '[', ']', '{', '}', '<', '>']);
    let span = |(start, _)| ClassifiedSpan { range: ByteOffset::new(start)..ByteOffset::new(start + 1), classification: Classification::PUNCTUATION };
    let update = ClassificationUpdate { range: ByteOffset::default()..ByteOffset::new(text.len()), spans: brackets.map(span).collect() };
    model.apply_classification_update(update, model.version());
    model
}

/// Returns what of `model` is colored in a view that is scrolled `scroll_left` columns to the right.
fn colored(model: &EditorModel, scroll_left: f32) -> Vec<Colored> {
    let theme = Theme::dark();
    let geometry = EditorGeometry::new(&theme.metrics, model.settings(), ZoomLevel::NORMAL, 7.0, model.snapshot().line_count(), InheritanceMarginPlace::Hidden);
    let viewport = Viewport { scroll_top: 0.0, scroll_left, width: 800.0, height: 200.0 };
    let frame = EditorFrame::build(model, &geometry, viewport);
    let place_of = |color| theme.colors.bracket_levels.iter().position(|known| *known == color).unwrap_or(usize::MAX);
    colored_columns(model, &frame, geometry.columns_in(viewport.width), &theme.colors)
        .into_iter()
        .map(|(line, columns, color)| (line, columns, place_of(color)))
        .collect()
}

/// Covers BRACKET-020 and BRACKET-021.
#[test]
fn colored_columns_when_brackets_are_in_view_should_color_them_by_their_level() {
    let cases = [
        ("no bracket", "a", 0.0, vec![]),
        ("a pair in another", "f([])", 0.0, vec![(1, 1..2, 0), (1, 2..3, 1), (1, 3..4, 1), (1, 4..5, 0)]),
        ("over two lines", "{\n}", 0.0, vec![(1, 0..1, 0), (2, 0..1, 0)]),
        ("without a partner", "()(", 0.0, vec![(1, 0..1, 0), (1, 1..2, 0)]),
        ("angle brackets", "<()>", 0.0, vec![(1, 1..2, 0), (1, 2..3, 0)]),
        ("behind a tab and characters of several bytes", "\té(中)", 0.0, vec![(1, 5..6, 0), (1, 7..8, 0)]),
        ("in a view that is scrolled to the right", "([])", 2.0, vec![(1, 2..3, 1), (1, 3..4, 0)]),
        ("the fifth level", "{{{{{}}}}}", 4.0, vec![(1, 4..5, 0), (1, 5..6, 0), (1, 6..7, 3), (1, 7..8, 2), (1, 8..9, 1), (1, 9..10, 0)]),
    ];
    for (case, text, scroll_left, expected) in cases {
        // Act
        let columns = colored(&document(text), scroll_left);

        // Assert
        assert_eq!(columns, expected, "case: {case}");
    }
}

/// Covers BRACKET-020 and BRACKET-031: hidden lines are left out, and the ones behind them keep their level.
#[test]
fn colored_columns_when_a_region_is_collapsed_should_color_the_lines_that_are_shown() {
    // Arrange
    let mut model = document("{\n{\n[]\n}\n[]\n}");
    let (open, close) = (ByteOffset::new(2), ByteOffset::new(7));
    let region = StructureRegion { header: open, start: open, open, close, kind: StructureKind::Block };
    model.set_regions(vec![region], model.version());

    // Act
    model.toggle_outlining_at_line(LineIndex::new(1));

    // Assert
    let shown = colored(&model, 0.0);
    assert!(!shown.iter().any(|(line, ..)| *line == 3), "{shown:?}");
    assert!(shown.ends_with(&[(5, 0..1, 1), (5, 1..2, 1), (6, 0..1, 0)]), "{shown:?}");
}

/// Covers BRACKET-020 and INVISCHAR-031: behind a placeholder the color is on the bracket, where that is drawn.
#[test]
fn colored_columns_when_a_placeholder_is_before_the_brackets_should_color_them_where_they_are_drawn() {
    // Arrange: the placeholder takes the columns 1 to 7.
    let mut model = document("a\u{202e}(b)");
    model.show_invisible_characters(InvisibleCharacters { should_show_bidirectional_controls: true, ..InvisibleCharacters::default() });

    // Act
    let (whole, scrolled) = (colored(&model, 0.0), colored(&model, 4.0));

    // Assert
    assert_eq!(whole, [(1, 7..8, 0), (1, 9..10, 0)]);
    assert_eq!(scrolled, whole, "the view begins inside the placeholder");
}

/// Opens a C# file with `()` in an editor, whose brackets get the color of punctuation.
///
/// # Errors
///
/// Returns why the file could not be written.
fn open(context: &TestAppContext) -> Result<Entity<EditorView>, String> {
    open_text(context, "()")
}

/// Does what [`open`] does with a file with `text`.
///
/// # Errors
///
/// Returns why the file could not be written.
fn open_text(context: &TestAppContext, text: &str) -> Result<Entity<EditorView>, String> {
    let folder = tempfile::tempdir().map_err(|error| error.to_string())?;
    let path = folder.path().join("Shelf.cs");
    fs::write(&path, text).map_err(|error| error.to_string())?;
    let classifier = FakeClassifier::default();
    classifier.classify_word("(", Classification::PUNCTUATION);
    classifier.classify_word(")", Classification::PUNCTUATION);
    let editor = context.update(|app| {
        app.set_global(ActiveTheme(Theme::dark()));
        app.set_global(StatusMessage::default());
        let support = LanguageSupport {
            can_handle: |_| true,
            structure_provider: None,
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
    Ok(editor)
}

/// A mark whose text has a color of its own.
static MARK_WITH_TEXT_COLOR: TextMarkKind = TextMarkKind {
    id: "test.mark-with-text-color",
    order: 30,
    fill: |colors| colors.matching_bracket,
    border: None,
    scroll_bar: None,
    text: Some(|colors| colors.not_implemented_text),
    margin_icon: None,
    line_bar: None,
};

/// Returns the columns of the first line in `editor` that have another color than their own, in the order in which the colors are given to them.
fn text_colors(editor: &Entity<EditorView>, context: &TestAppContext) -> Vec<(Range<usize>, ThemeColor)> {
    editor.read_with(context, |view, _| {
        let Some(model) = view.model() else { return Vec::new() };
        let theme = Theme::dark();
        let geometry = EditorGeometry::new(&theme.metrics, model.settings(), ZoomLevel::NORMAL, 7.0, 1, InheritanceMarginPlace::Hidden);
        let viewport = Viewport { scroll_top: 0.0, scroll_left: 0.0, width: 800.0, height: 200.0 };
        let frame = EditorFrame::build(model, &geometry, viewport);
        view.text_colors(model, &frame, (&geometry, viewport), &theme.colors).into_iter().map(|(_, columns, color)| (columns, color)).collect()
    })
}

/// Covers BRACKET-030: the colors are off by default, and the setting takes effect at once in every open editor.
#[test]
fn set_setting_when_editors_are_open_should_color_the_brackets_in_each_and_stop_again() {
    // Arrange
    let context = TestAppContext::single();
    let editors = [open(&context).expect("the file opens"), open(&context).expect("the file opens")];
    let counts = || editors.each_ref().map(|editor| text_colors(editor, &context).len());
    let by_default = counts();

    // Act
    context.update(|app| SettingsRegistry::set(app, &BRACE_PAIR_COLORIZATION, true));
    context.run_until_parked();
    let when_on = counts();
    context.update(|app| SettingsRegistry::set(app, &BRACE_PAIR_COLORIZATION, false));
    context.run_until_parked();

    // Assert
    assert_eq!((by_default, when_on, counts()), ([0, 0], [2, 2], [0, 0]));
}

/// Covers BRACKET-023: the color that a mark gives to the text goes before that of a bracket's level.
#[test]
fn text_colors_when_a_mark_with_a_text_color_is_on_a_bracket_should_give_that_of_the_mark_last() {
    // Arrange
    let mut context = TestAppContext::single();
    let editor = open(&context).expect("the file opens");
    context.update(|app| SettingsRegistry::set(app, &BRACE_PAIR_COLORIZATION, true));
    context.run_until_parked();

    // Act
    editor.update(&mut context, |view, _| {
        let version = view.model().map_or_default(EditorModel::version);
        let place = ByteOffset::default()..ByteOffset::new(1);
        view.marks.set(&MARK_WITH_TEXT_COLOR, TextMarks::new(Arc::from([place]), version).ok());
    });

    // Assert
    let colors = Theme::dark().colors;
    let [level, ..] = colors.bracket_levels;
    assert_eq!(text_colors(&editor, &context), [(0..1, level), (1..2, level), (0..1, colors.not_implemented_text)]);
}

/// Covers BRACKET-031: far to the right in a very long line, behind characters of other widths, the colors are on the brackets once these were found in the
/// background, and typing before them moves the colors along at once.
#[test]
fn colored_columns_when_a_very_long_line_is_scrolled_should_color_what_is_in_view() {
    // Arrange
    let mut model = document(&format!("\t\u{e9}{}", "f(a[0]); ".repeat(100_000)));
    let at_first = colored(&model, 90_003.0);
    if let Some(classification) = model.brackets_to_find() {
        classification.find_brackets();
    }

    // Act
    let found = colored(&model, 90_003.0);
    model.set_selection(Selection::caret(ByteOffset::new(3)));
    model.insert_text("xy").expect("the letters can be typed");
    let typed = colored(&model, 90_005.0);

    // Assert: the tab and the letter take five columns.
    assert_eq!(at_first, []);
    assert!(found.starts_with(&[(1, 90_006..90_007, 0), (1, 90_008..90_009, 1), (1, 90_010..90_011, 1), (1, 90_011..90_012, 0)]), "{found:?}");
    let moved: Vec<Colored> = found.into_iter().map(|(line, columns, color)| (line, columns.start + 2..columns.end + 2, color)).collect();
    assert_eq!(typed, moved);
}

/// Covers BRACKET-031: when a very long line is opened, its brackets are found in the background, and after a letter was typed they are found again.
#[test]
fn classify_when_a_line_is_very_long_should_find_its_brackets_in_the_background() {
    // Arrange
    let mut context = TestAppContext::single();
    let editor = open_text(&context, &"()".repeat(200_000)).expect("the file opens");
    let is_found = |app: &TestAppContext| editor.read_with(app, |view, _| view.model().is_some_and(|model| model.brackets_to_find().is_none()));
    let at_first = is_found(&context);

    // Act
    editor
        .update(&mut context, |view, view_context| {
            view.run_action(EditorAction::Edit(EditAction::InsertText), &CommandArguments::default().with("text", "x"), view_context)
        })
        .expect("the letter can be typed");
    let when_typed = is_found(&context);
    context.run_until_parked();

    // Assert
    assert_eq!((at_first, when_typed, is_found(&context)), (true, false, true));
}
