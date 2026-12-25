//! Unit tests for the places of placeholders in a frame.

use std::ops::Range;

use rustide_editor::{ColumnLayout, EditorModel, EditorSettings, InvisibleCharacters, ZoomLevel};
use rustide_text::LineEnding;
use rustide_theme::Theme;

use super::{placeholders_in, with_codes};
use crate::{
    editor_frame::{EditorFrame, Viewport},
    editor_geometry::{EditorGeometry, InheritanceMarginPlace},
};

/// The width of a character in these tests.
const CHARACTER_WIDTH: f32 = 7.0;

/// What a frame shows of the placeholders in a text.
struct SeenPlaceholders {
    /// The line of each and the columns it takes.
    columns: Vec<(usize, Range<usize>)>,
    /// The column where the box of each begins, and how many columns wide it is.
    boxes: Vec<(f32, f32)>,
    /// The text of the rows as it is drawn.
    rows: Vec<String>,
}

/// Returns what is shown of `text` in a view that is scrolled `scroll_left` columns to the right, with the characters that turn the direction of text shown
/// when `is_shown` says so.
fn seen_in(text: &str, scroll_left: f32, is_shown: bool) -> SeenPlaceholders {
    let invisible_characters = InvisibleCharacters { should_show_bidirectional_controls: is_shown, ..InvisibleCharacters::default() };
    let model = EditorModel::new(text, LineEnding::LineFeed, EditorSettings { invisible_characters, ..EditorSettings::default() });
    let theme = Theme::dark();
    let geometry = EditorGeometry::new(
        &theme.metrics,
        model.settings(),
        ZoomLevel::NORMAL,
        CHARACTER_WIDTH,
        model.snapshot().line_count(),
        InheritanceMarginPlace::Hidden,
    );
    let viewport = Viewport { scroll_top: 0.0, scroll_left, width: 400.0, height: 200.0 };
    let frame = EditorFrame::build(&model, &geometry, viewport);
    let placeholders = placeholders_in(&model, &frame, (&geometry, viewport), &theme.colors);
    assert!(placeholders.text_colors.iter().all(|(.., color)| *color == theme.colors.character_placeholder));
    let column_of = |left: f32| ((left - geometry.text_left) / CHARACTER_WIDTH + scroll_left).round();
    SeenPlaceholders {
        columns: placeholders.text_colors.into_iter().map(|(line, columns, _)| (line, columns)).collect(),
        boxes: placeholders.boxes.iter().map(|place| (column_of(place.left), (place.width / CHARACTER_WIDTH).round())).collect(),
        rows: frame.rows.into_iter().map(|row| row.text).collect(),
    }
}

/// Covers INVISCHAR-010 and INVISCHAR-011: the code of the character stands in its place, and its box is around exactly the letters of the code.
#[test]
fn placeholders_in_when_characters_turn_the_direction_should_box_their_codes() {
    // Act
    let seen = seen_in("a\u{202e}b\n\u{2066}\u{61c}", 0.0, true);

    // Assert
    assert_eq!(seen.rows, ["aU+202Eb", "U+2066U+061C"]);
    assert_eq!(seen.columns, [(1, 1..7), (2, 0..6), (2, 6..12)]);
    assert_eq!(seen.boxes, [(1.0, 6.0), (0.0, 6.0), (6.0, 6.0)]);
}

/// Covers INVISCHAR-011: a placeholder that is partly left of the view is cut off there, and its box still belongs to the whole of it.
#[test]
fn placeholders_in_when_the_view_begins_inside_one_should_keep_its_box() {
    // Act
    let seen = seen_in("a\u{202e}b", 4.0, true);

    // Assert
    assert_eq!(seen.rows, ["02Eb"]);
    assert_eq!((seen.columns, seen.boxes), (vec![(1, 1..7)], vec![(1.0, 6.0)]));
}

/// Covers INVISCHAR-013.
#[test]
fn placeholders_in_when_the_setting_is_off_should_leave_the_text_as_it_is() {
    // Act
    let seen = seen_in("a\u{202e}b", 0.0, false);

    // Assert
    assert_eq!(seen.rows, ["a\u{202e}b"]);
    assert_eq!((seen.columns, seen.boxes), (vec![], vec![]));
}

/// Covers INVISCHAR-033: a name that is shown outside its line has the codes in it, and one without such characters stays as it is.
#[test]
fn with_codes_when_a_name_has_placeholders_should_write_their_codes() {
    // Arrange
    let layout = ColumnLayout::new(4, InvisibleCharacters { should_show_bidirectional_controls: true, ..InvisibleCharacters::default() });

    // Act
    let names = ["a\u{202e}b", "plain \u{e9}"].map(|name| with_codes(name, layout));

    // Assert
    assert_eq!(names, ["aU+202Eb", "plain \u{e9}"]);
}
