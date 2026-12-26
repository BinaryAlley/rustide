//! Unit tests for [`TextGeometry`].

use gpui::{Bounds, point, px, size};
use rustide_workspace::{OutputEntry, OutputLimits, OutputSnapshot, OutputText};

use crate::{OutputPlace, OutputReading, OutputScroll, TextGeometry};

/// An area of five rows and a half with room for twenty columns, away from the window's corner.
fn geometry() -> TextGeometry {
    let area = Bounds::new(point(px(100.0), px(50.0)), size(px(175.0), px(110.0)));
    TextGeometry { area, row_height: 20.0, column_width: 8.0, inset: 13.0 }
}

/// Returns thirty lines, "line 0" and so on.
fn lines() -> OutputSnapshot {
    let output = OutputText::new(OutputLimits::default());
    output.append((0..30).map(|index| OutputEntry { text: format!("line {index}"), project_number: None, message: None }));
    output.snapshot()
}

#[test]
fn viewport_when_asked_should_count_the_rows_and_the_whole_columns() {
    // Act
    let viewport = geometry().viewport();

    // Assert
    assert_eq!((viewport.rows, viewport.columns), (5.5, 20));
}

#[test]
fn place_at_when_a_row_and_a_column_are_drawn_somewhere_should_find_them_there() {
    // Arrange
    let (geometry, snapshot) = (geometry(), lines());
    let scroll = OutputScroll { line: 10, hidden_part: 0.5, column: 2 };

    for (line, column) in [(10, 2), (11, 4), (14, 7)] {
        let (top, left) = (geometry.row_top(line, scroll), geometry.column_left(column, scroll));

        // Act
        let place = geometry.place_at(geometry.area.origin + point(px(left + 1.0), px(top.max(0.0) + 1.0)), scroll, &snapshot);

        // Assert
        assert_eq!((place.line, place.offset), (line, column), "line {line}, column {column}");
    }
}

#[test]
fn place_at_when_the_position_is_outside_the_text_should_give_the_nearest_place() {
    // Arrange
    let (geometry, snapshot) = (geometry(), lines());
    let at_the_end = OutputScroll { line: 28, ..OutputScroll::default() };
    let cases = [
        (point(px(0.0), px(0.0)), OutputScroll::default(), (0, 0)),
        (point(px(900.0), px(60.0)), OutputScroll::default(), (0, 6)),
        (point(px(0.0), px(900.0)), OutputScroll::default(), (5, 0)),
        (point(px(900.0), px(900.0)), at_the_end, (29, 7)),
    ];

    for (position, scroll, expected) in cases {
        // Act
        let place = geometry.place_at(position, scroll, &snapshot);

        // Assert
        assert_eq!((place.line, place.offset), expected, "position: {position:?}");
    }
}

/// Covers CTXMENU-010: the menu that a key asks for opens below the caret, or in the corner of the text while the caret is not drawn.
#[test]
fn menu_place_when_the_caret_is_drawn_or_not_should_be_below_it_or_in_the_corner() {
    // Arrange
    let (geometry, snapshot) = (geometry(), lines());
    let caret = OutputPlace { line: 2, offset: 4 };
    let mut reading = OutputReading::default().caught_up(&snapshot, geometry.viewport());
    reading.place_caret(caret, false, &snapshot);
    reading.reveal(caret, &snapshot);
    let scroll = reading.scroll(&snapshot);

    // Act
    let below_the_caret = geometry.menu_place(&reading, &snapshot);
    reading.scroll_by(20.0, 0, &snapshot);
    let in_the_corner = geometry.menu_place(&reading, &snapshot);

    // Assert
    let row_bottom = geometry.row_top(caret.line, scroll) + geometry.row_height;
    assert_eq!(below_the_caret, geometry.area.origin + point(px(geometry.column_left(4, scroll)), px(row_bottom)));
    assert_eq!(in_the_corner, geometry.area.origin);
}
