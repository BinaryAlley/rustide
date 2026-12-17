//! Unit tests for [`EditorGeometry`] and the scroll bar functions.

use rustide_editor::{DisplayRow, EditorSettings, ZoomLevel};
use rustide_theme::Theme;

use crate::editor_geometry::{EditorArea, EditorGeometry, scroll_for_thumb, to_count, to_float, vertical_thumb};

/// The character width the tests use at 100%.
const CHARACTER_WIDTH: f32 = 7.6;

/// Returns the geometry of the Dark theme at `percent` zoom for a text of `lines` lines.
fn geometry(percent: u16, lines: usize, settings: &EditorSettings) -> EditorGeometry {
    let zoom = ZoomLevel::new(percent);
    EditorGeometry::new(&Theme::dark().metrics, settings, zoom, CHARACTER_WIDTH * zoom.factor(), lines)
}

#[test]
fn new_when_called_should_order_the_margins_left_to_right() {
    // Act
    let layout = geometry(100, 48, &EditorSettings::default());

    // Assert
    let edges = [layout.indicator_right, layout.line_numbers_right, layout.change_mark_left, layout.outlining_left, layout.text_left];
    assert!(edges.windows(2).all(|pair| pair.first() < pair.last()), "EDITOR-002: {edges:?}");
    assert!(layout.outlining_center > layout.outlining_left && layout.outlining_center < layout.text_left);
}

#[test]
fn new_when_zoomed_should_scale_the_margins_rows_and_text_together() {
    // Act
    let normal = geometry(100, 48, &EditorSettings::default());
    let zoomed = geometry(200, 48, &EditorSettings::default());

    // Assert
    assert!(zoomed.text_left > normal.text_left, "EDITOR-043");
    assert!(zoomed.line_height > normal.line_height);
    assert!(zoomed.character_width > normal.character_width);
    assert!(zoomed.indicator_right > normal.indicator_right);
}

#[test]
fn new_when_numbers_or_outlining_are_hidden_or_lines_are_many_should_resize_the_margins() {
    // Arrange
    let hidden = EditorSettings { should_show_line_numbers: false, should_show_outlining: false, ..EditorSettings::default() };

    // Act
    let shown = geometry(100, 48, &EditorSettings::default());
    let without = geometry(100, 48, &hidden);
    let many_lines = geometry(100, 1_000_000, &EditorSettings::default());

    // Assert
    assert!(without.text_left < shown.text_left);
    assert!(many_lines.line_numbers_right > shown.line_numbers_right, "seven digits need more room than four");
}

#[test]
fn area_at_when_moving_right_should_pass_every_area_in_order() {
    // Arrange
    let layout = geometry(100, 48, &EditorSettings::default());

    // Act
    let areas = [0.0, layout.line_numbers_right + 1.0, layout.outlining_left + 1.0, layout.text_left + 1.0].map(|x| layout.area_at(x));

    // Assert
    assert_eq!(areas, [EditorArea::Numbers, EditorArea::SelectionMargin, EditorArea::Outlining, EditorArea::Text]);
}

#[test]
fn row_at_and_column_at_when_scrolled_should_invert_y_of_row_and_x_of_column() {
    // Arrange
    let layout = geometry(100, 48, &EditorSettings::default());

    // Act
    let y = layout.y_of_row(DisplayRow::new(12), 4.0);
    let x = layout.x_of_column(9.0, 2.0);

    // Assert
    assert_eq!(layout.row_at(y + 1.0, 4.0), DisplayRow::new(12));
    assert_eq!(layout.column_at(x + 1.0, 2.0), 9);
    assert_eq!(layout.column_at(0.0, 0.0), 0, "left of the text gives the first column");
}

#[test]
fn rows_in_and_columns_in_when_the_space_is_tiny_should_give_at_least_one() {
    // Arrange
    let layout = geometry(100, 48, &EditorSettings::default());

    // Act
    let counts = (layout.rows_in(0.0), layout.columns_in(0.0), layout.rows_in(layout.line_height * 10.5));

    // Assert
    assert_eq!(counts, (1, 1, 10));
}

#[test]
fn to_count_when_values_are_negative_or_not_numbers_should_give_zero() {
    // Act
    let counts = [-3.0, f32::NAN, 0.0, 2.9, f32::INFINITY].map(to_count);

    // Assert
    assert_eq!(counts, [0, 0, 0, 2, usize::MAX]);
    assert!((to_float(12) - 12.0).abs() < f32::EPSILON);
}

#[test]
fn vertical_thumb_when_scrolled_to_the_ends_should_touch_the_track_ends() {
    // Arrange
    let track = 600.0;

    // Act
    let (top_at_start, height) = vertical_thumb(0.0, 1_000, 30, track);
    let (top_at_end, _) = vertical_thumb(999.0, 1_000, 30, track);
    let (_, tiny) = vertical_thumb(0.0, 1_000_000, 30, track);
    let (_, whole) = vertical_thumb(0.0, 1, 30, track);

    // Assert
    assert!(top_at_start.abs() < f32::EPSILON);
    assert!((top_at_end + height - track).abs() < 0.01, "EDITOR-036");
    assert!(tiny >= 16.0, "the thumb keeps a size that can be grabbed");
    assert!(whole <= track);
}

#[test]
fn scroll_for_thumb_when_given_a_thumb_position_should_invert_vertical_thumb() {
    // Arrange
    let (top, _) = vertical_thumb(400.0, 1_000, 30, 600.0);

    // Act
    let rows = scroll_for_thumb(top, 1_000, 30, 600.0);

    // Assert
    assert!((rows - 400.0).abs() < 0.5, "{rows}");
    assert!(scroll_for_thumb(50.0, 1, 30, 600.0).abs() < f32::EPSILON, "a text that fits does not scroll");
}
