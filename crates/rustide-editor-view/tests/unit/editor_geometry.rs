//! Unit tests for [`EditorGeometry`] and the scroll bar functions.

use rustide_editor::{DisplayRow, EditorSettings, ZoomLevel};
use rustide_theme::Theme;

use crate::editor_geometry::{
    EditorArea, EditorGeometry, InheritanceMarginPlace, columns_for_thumb, height_of_rows, horizontal_thumb, mark_top, row_thumb, rows_to_hold,
    scroll_for_thumb, to_count, to_float, vertical_thumb,
};

/// The character width the tests use at 100%.
const CHARACTER_WIDTH: f32 = 7.6;

/// Returns the geometry of the Dark theme at `percent` zoom for a text of `lines` lines.
fn geometry(percent: u16, lines: usize, settings: &EditorSettings) -> EditorGeometry {
    geometry_with(percent, lines, settings, InheritanceMarginPlace::Separate)
}

/// Returns the geometry of the Dark theme at `percent` zoom for a text of `lines` lines with the inheritance margin as `place` says.
fn geometry_with(percent: u16, lines: usize, settings: &EditorSettings, place: InheritanceMarginPlace) -> EditorGeometry {
    let zoom = ZoomLevel::new(percent);
    EditorGeometry::new(&Theme::dark().metrics, settings, zoom, CHARACTER_WIDTH * zoom.factor(), lines, place)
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

/// Covers GITLINK-040: the margin with notes is left of everything, grows with the zoom and moves the rest.
#[test]
fn with_notes_margin_when_called_should_move_everything_else_right() {
    for (percent, place) in [(100, InheritanceMarginPlace::Separate), (200, InheritanceMarginPlace::Combined)] {
        // Arrange
        let without = geometry_with(percent, 48, &EditorSettings::default(), place);

        // Act
        let layout = without.with_notes_margin(200.0);

        // Assert
        let width = 200.0 * without.scale;
        let moved = [
            (layout.indicator_left, 0.0),
            (layout.indicator_right, without.indicator_right),
            (layout.inheritance_left, without.inheritance_left),
            (layout.line_numbers_right, without.line_numbers_right),
            (layout.change_mark_left, without.change_mark_left),
            (layout.outlining_left, without.outlining_left),
            (layout.outlining_center, without.outlining_center),
            (layout.text_left, without.text_left),
            (layout.inheritance_icon_left(16.0), without.inheritance_icon_left(16.0)),
        ];
        assert!(moved.iter().all(|(now, before)| (now - before - width).abs() < 0.01), "{percent}: {moved:?}");
        assert!((layout.indicator_width() - without.indicator_width()).abs() < 0.01 && layout.has_indicator_margin());
        assert!(!without.without_indicator_margin().with_notes_margin(200.0).has_indicator_margin(), "it stays hidden: {percent}");
        assert_eq!(layout.area_at(1.0), EditorArea::Numbers);
    }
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

/// Covers EDITOR-037: the mark of a row in view is beside the thumb, and that of the row in the middle of the view beside its middle, wherever the view is.
#[test]
fn mark_top_when_the_row_is_in_view_should_be_where_the_thumb_is() {
    let (visible, track, mark) = (40, 670.0, 2.0);
    for rows in [45, 800, 5_000] {
        for first in [0, rows / 3, rows * 3 / 4, rows - 1] {
            // Arrange
            let (thumb_top, thumb_height) = vertical_thumb(to_float(first), rows, visible, track);

            // Act
            let top_of = |row: usize| mark_top(to_float(row), rows, visible, track, mark);

            // Assert
            let case = format!("{first} of {rows} rows");
            let last = (first + visible - 1).min(rows - 1);
            assert!(top_of(first) >= thumb_top - mark, "{case}: the first row in view");
            assert!(top_of(last) + mark <= thumb_top + thumb_height + mark, "{case}: the last row in view");
            let middle = first + visible / 2;
            if middle < rows {
                assert!((top_of(middle) - thumb_top - thumb_height / 2.0).abs() <= 2.0 * mark, "{case}: the row in the middle");
            }
        }
    }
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

/// The widths and heights a scroll bar can have: none at all, less than a thumb should have, and enough.
const TRACKS: [f32; 6] = [-5.0, 0.0, 0.5, 7.9, 8.0, 600.0];

#[test]
fn vertical_thumb_when_the_track_is_shorter_than_a_thumb_should_stay_inside_it() {
    for track in TRACKS {
        for (scroll_top, rows) in [(0.0, 1), (0.0, 100_000), (99_999.0, 100_000)] {
            // Act
            let (top, height) = vertical_thumb(scroll_top, rows, 30, track);

            // Assert
            let end = track.max(0.0);
            assert!(height >= 0.0 && top >= 0.0 && top + height <= end + 0.01, "EDITOR-036: {top} and {height} in {track}");
        }
    }
}

/// Covers EDITOR-039 with the crash of an editor with less than 8 px for the bar.
#[test]
fn horizontal_thumb_when_the_track_is_narrower_than_a_thumb_should_stay_inside_it() {
    for track in TRACKS {
        for (scroll_left, columns) in [(0.0, 1.0), (0.0, 10_000.0), (9_990.0, 10_000.0), (20_000.0, 10_000.0)] {
            // Act
            let (left, width) = horizontal_thumb(scroll_left, columns, 10.0, track);

            // Assert
            let end = track.max(0.0);
            assert!(width >= 0.0 && left >= 0.0 && left + width <= end + 0.01, "EDITOR-039: {left} and {width} in {track}");
        }
    }
}

#[test]
fn horizontal_thumb_when_there_is_room_should_show_which_columns_are_in_view() {
    // Act
    let (at_start, width) = horizontal_thumb(0.0, 400.0, 100.0, 600.0);
    let (scrolled, _) = horizontal_thumb(100.0, 400.0, 100.0, 600.0);
    let (at_end, _) = horizontal_thumb(300.0, 400.0, 100.0, 600.0);
    let (_, smallest) = horizontal_thumb(0.0, 100_000.0, 100.0, 600.0);

    // Assert
    assert!(at_start.abs() < f32::EPSILON);
    assert!((width - 150.0).abs() < 0.01, "EDITOR-039: a quarter of the columns is in view: {width}");
    assert!((scrolled - 150.0).abs() < 0.01, "{scrolled}");
    assert!((at_end + width - 600.0).abs() < 0.01, "{at_end}");
    assert!(smallest >= 8.0, "the thumb keeps a size that can be seen: {smallest}");
}

/// Covers EDITOR-137: the place that the thumb is dragged to says how far the text is scrolled, and no further than to an end of the bar.
#[test]
fn columns_for_thumb_when_given_a_thumb_position_should_invert_horizontal_thumb_and_stop_at_the_ends() {
    // Arrange
    let (left, _) = horizontal_thumb(100.0, 400.0, 100.0, 600.0);

    // Act
    let columns = columns_for_thumb(left, 400.0, 100.0, 600.0);
    let before_the_bar = columns_for_thumb(-50.0, 400.0, 100.0, 600.0);
    let past_the_bar = columns_for_thumb(5_000.0, 400.0, 100.0, 600.0);
    let all_in_view = columns_for_thumb(50.0, 80.0, 100.0, 600.0);

    // Assert
    assert!((columns - 100.0).abs() < 0.5, "{columns}");
    assert!(before_the_bar.abs() < f32::EPSILON, "{before_the_bar}");
    assert!((past_the_bar - 300.0).abs() < 0.01, "the last column is the last one in view: {past_the_bar}");
    assert!(all_in_view.abs() < f32::EPSILON, "a text that fits does not scroll: {all_in_view}");
}

#[test]
fn row_thumb_when_the_track_is_short_or_the_list_is_scrolled_to_its_ends_should_stay_inside_the_track() {
    for track in TRACKS {
        for first in [0, 50, 91, 200] {
            // Act
            let (top, height) = row_thumb(first, 100, 9, track, 10.0);

            // Assert
            let end = track.max(0.0);
            assert!(height >= 0.0 && top >= 0.0 && top + height <= end + 0.01, "COMPLETION-106: {top} and {height} in {track}");
        }
    }
    let (last_top, height) = row_thumb(91, 100, 9, 600.0, 10.0);
    assert!((last_top + height - 600.0).abs() < 0.01, "COMPLETION-106: at the last row the thumb touches the end");
}

/// Covers INHERIT-001: the inheritance margin lies between the indicator margin and the line numbers, 18 px wide at 100%, and moves them right.
#[test]
fn new_with_the_inheritance_margin_should_put_it_between_the_indicator_and_the_numbers() {
    // Arrange
    let metrics = Theme::dark().metrics;
    let settings = EditorSettings::default();

    // Act
    let layout = geometry(100, 48, &settings);
    let without = geometry_with(100, 48, &settings, InheritanceMarginPlace::Hidden);

    // Assert
    let margin = metrics.editor_inheritance_margin.get();
    assert!((layout.inheritance_width - margin).abs() < f32::EPSILON, "INHERIT-001: {} is not {margin}", layout.inheritance_width);
    assert!((layout.inheritance_left - layout.indicator_right).abs() < f32::EPSILON, "the margin starts at the indicator margin");
    assert!(layout.line_numbers_right > without.line_numbers_right, "the line numbers move right");
    assert!((layout.text_left - without.text_left - margin).abs() < f32::EPSILON, "the text moves right by the margin's width");
    assert_eq!(layout.area_at(layout.inheritance_left + margin / 2.0), EditorArea::InheritanceMargin);
    assert_eq!(layout.area_at(layout.inheritance_left + margin + 1.0), EditorArea::Numbers, "the line numbers are right of the margin");
    assert_eq!(layout.area_at(layout.indicator_right / 2.0), EditorArea::Numbers, "the indicator margin is left of the margin");
}

/// Covers INHERIT-001 and EDITOR-043: the inheritance margin scales with the editor zoom.
#[test]
fn new_with_the_inheritance_margin_when_zoomed_should_scale_its_width() {
    // Arrange
    let metrics = Theme::dark().metrics;
    let margin = metrics.editor_inheritance_margin.get();

    // Act
    let half = geometry(50, 48, &EditorSettings::default());
    let normal = geometry(100, 48, &EditorSettings::default());
    let double = geometry(200, 48, &EditorSettings::default());

    // Assert
    assert!((half.inheritance_width - margin * 0.5).abs() < 0.01, "{}", half.inheritance_width);
    assert!((normal.inheritance_width - margin).abs() < f32::EPSILON);
    assert!((double.inheritance_width - margin * 2.0).abs() < 0.01, "{}", double.inheritance_width);
}

/// Covers INHERIT-001 and INHERIT-008: without its own margin there is no strip, and the icons have nowhere of their own.
#[test]
fn new_with_the_inheritance_margin_hidden_or_combined_should_take_no_width() {
    // Arrange
    let settings = EditorSettings::default();

    // Act
    let separate = geometry(100, 48, &settings);
    let hidden = geometry_with(100, 48, &settings, InheritanceMarginPlace::Hidden);
    let combined = geometry_with(100, 48, &settings, InheritanceMarginPlace::Combined);

    // Assert
    for layout in [hidden, combined] {
        assert!(layout.inheritance_width.abs() < f32::EPSILON, "INHERIT-001: {}", layout.inheritance_width);
        assert!((layout.text_left - hidden.text_left).abs() < f32::EPSILON, "no width is taken");
        assert!((layout.text_left - combined.text_left).abs() < f32::EPSILON, "the combined margin takes no width");
        assert_eq!(layout.area_at(layout.indicator_right + 1.0), EditorArea::Numbers, "no strip of its own");
    }
    assert!(hidden.text_left < separate.text_left, "the margin is not reserved");
    assert!((combined.inheritance_left - combined.indicator_right).abs() < f32::EPSILON, "the combined icons center on the indicator margin");
}

/// Covers EDITOR-003 and EDITOR-009: without a margin what is right of it moves left by its width, at every zoom, and nothing left of it moves.
#[test]
fn without_margins_when_called_should_close_the_gap_and_keep_the_areas_in_order() {
    for percent in [50, 100, 200] {
        // Arrange
        let whole = geometry(percent, 48, &EditorSettings::default());
        let is_same = |first: f32, second: f32| (first - second).abs() < 0.01;

        // Act
        let without_indicator = whole.without_indicator_margin();
        let without_selection = whole.without_selection_margin();
        let without_both = whole.without_indicator_margin().without_selection_margin();

        // Assert
        let indicator = whole.indicator_right;
        assert!(is_same(without_indicator.indicator_right, 0.0) && is_same(without_indicator.inheritance_left, 0.0), "{percent}");
        assert!(is_same(whole.text_left - without_indicator.text_left, indicator), "{percent}");
        assert!(is_same(whole.line_numbers_right - without_indicator.line_numbers_right, indicator), "{percent}");
        assert!(is_same(whole.outlining_center - without_indicator.outlining_center, indicator), "{percent}");
        let selection = whole.outlining_left - whole.line_numbers_right;
        assert!(selection > 0.0 && is_same(whole.text_left - without_selection.text_left, selection), "{percent}");
        assert!(is_same(whole.outlining_center - without_selection.outlining_center, selection), "{percent}");
        assert!(is_same(without_selection.line_numbers_right, whole.line_numbers_right) && !without_selection.has_selection_margin(), "{percent}");
        assert!(is_same(whole.text_left - without_both.text_left, indicator + selection), "{percent}");
        for layout in [without_selection, without_both] {
            let areas = [layout.line_numbers_right - 1.0, layout.line_numbers_right + 1.0, layout.text_left + 1.0].map(|x| layout.area_at(x));
            assert_eq!(areas, [EditorArea::Numbers, EditorArea::Outlining, EditorArea::Text], "{percent}");
        }
        assert_eq!(without_indicator.area_at(1.0), EditorArea::InheritanceMargin, "{percent}: the margin beside the one that is gone is at the edge");
    }
}

/// Covers INHERIT-002, INHERIT-007 and INHERIT-008: an icon sits centered in its own margin, or centered in the indicator margin when combined.
#[test]
fn inheritance_icon_left_should_center_the_icon_in_its_margin() {
    // Arrange
    let metrics = Theme::dark().metrics;
    let side = metrics.editor_inheritance_margin.get();
    let settings = EditorSettings::default();

    // Act
    let separate = geometry_with(100, 48, &settings, InheritanceMarginPlace::Separate);
    let combined = geometry_with(100, 48, &settings, InheritanceMarginPlace::Combined);
    let zoomed = geometry_with(200, 48, &settings, InheritanceMarginPlace::Separate);

    // Assert
    assert!((separate.inheritance_icon_left(side) - separate.inheritance_left).abs() < f32::EPSILON);
    assert!((zoomed.inheritance_icon_left(side * 2.0) - zoomed.inheritance_left).abs() < f32::EPSILON);
    let centered = combined.inheritance_icon_left(side) + side / 2.0;
    assert!((centered - combined.indicator_right / 2.0).abs() < 0.01, "the combined icon is centered in the indicator margin: {centered}");
}

/// Covers PEEK-004: the room of an embedded editor is whole rows, as many as hold its height.
#[test]
fn rows_to_hold_when_the_height_is_no_whole_number_of_rows_should_round_up() {
    // Arrange
    let metrics = Theme::dark().metrics;
    let line_height = geometry(100, 48, &EditorSettings::default()).line_height;
    let height = 21.5 * line_height;

    // Act
    let rows = rows_to_hold(height, &metrics, ZoomLevel::new(100));

    // Assert
    assert_eq!(rows, 22);
    assert_eq!(rows_to_hold(22.0 * line_height, &metrics, ZoomLevel::new(100)), 22, "a whole number of rows is kept");
}

/// Covers PEEK-004: zooming the document changes how many of its rows hold the same height.
#[test]
fn rows_to_hold_when_zoomed_in_should_take_fewer_rows() {
    // Arrange
    let metrics = Theme::dark().metrics;
    let height = metrics.peek_view_height.get();

    // Act
    let (normal, zoomed) = (rows_to_hold(height, &metrics, ZoomLevel::new(100)), rows_to_hold(height, &metrics, ZoomLevel::new(200)));

    // Assert
    assert!(zoomed < normal, "{zoomed} rows at 200% and {normal} at 100%");
    assert!(zoomed >= normal / 2);
}

/// Covers PEEK-027: the height that a number of rows has is held by as many rows, at every zoom.
#[test]
fn height_of_rows_when_held_by_rows_again_should_take_as_many() {
    let metrics = Theme::dark().metrics;
    for percent in 20..=400 {
        for rows in [1, 7, 22, 99, 1_000] {
            // Act
            let height = height_of_rows(rows, &metrics, ZoomLevel::new(percent));

            // Assert
            assert_eq!(rows_to_hold(height, &metrics, ZoomLevel::new(percent)), rows, "at {percent}%: {height}");
        }
    }
}

#[test]
fn rows_to_hold_when_there_is_no_height_should_take_one_row() {
    // Act
    let rows = rows_to_hold(0.0, &Theme::dark().metrics, ZoomLevel::new(100));

    // Assert
    assert_eq!(rows, 1);
}
