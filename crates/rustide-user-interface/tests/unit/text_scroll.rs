//! Unit tests for how scroll bars scroll a text.

use gpui::{Axis, Bounds, point, px, size};
use rustide_workspace::{OutputEntry, OutputLimits, OutputSnapshot, OutputText};

use crate::{OutputReading, OutputViewport, ScrollDirection, ScrollMovement, TextGeometry};

/// An area of ten rows with room for twenty columns, away from the window's corner.
fn geometry() -> TextGeometry {
    let area = Bounds::new(point(px(100.0), px(50.0)), size(px(160.0), px(200.0)));
    TextGeometry { area, row_height: 20.0, column_width: 8.0, inset: 0.0 }
}

/// Returns a hundred lines of up to eighty characters, and how they are read from the top.
fn reading_from_the_top() -> (OutputSnapshot, OutputReading) {
    let output = OutputText::new(OutputLimits::default());
    output.append((0..100).map(|_| OutputEntry { text: "9".repeat(80), project_number: None, message: None }));
    let lines = output.snapshot();
    let mut reading = OutputReading::default().caught_up(&lines, geometry().viewport());
    reading.scroll_to_row(0.0, &lines);
    (lines, reading)
}

/// Covers OUTPUT-022, SCROLLBAR-010 and SCROLLBAR-011: an arrow scrolls by a line or a character, a press beside the thumb by a page, there and back; at the
/// start nothing moves any more.
#[test]
fn scroll_text_when_an_arrow_or_the_track_is_pressed_should_scroll_there_and_back() {
    let (step, page): (fn(_) -> _, fn(_) -> _) = (ScrollMovement::Step, ScrollMovement::Page);
    let cases = [(Axis::Vertical, step, (1, 0)), (Axis::Vertical, page, (9, 0)), (Axis::Horizontal, step, (0, 1)), (Axis::Horizontal, page, (0, 20))];
    assert_eq!(geometry().viewport(), OutputViewport { rows: 10.0, columns: 20 });
    for (axis, movement, expected) in cases {
        // Arrange
        let (lines, mut reading) = reading_from_the_top();
        let place = |read: &OutputReading| (read.scroll(&lines).line, read.scroll(&lines).column);

        // Act
        let has_moved = geometry().scroll_text(axis, movement(ScrollDirection::Onward), &mut reading, &lines);
        let there = place(&reading);
        let has_moved_back = geometry().scroll_text(axis, movement(ScrollDirection::Back), &mut reading, &lines);
        let has_moved_on = geometry().scroll_text(axis, movement(ScrollDirection::Back), &mut reading, &lines);

        // Assert
        assert_eq!((there, place(&reading)), (expected, (0, 0)), "{axis:?}");
        assert_eq!((has_moved, has_moved_back, has_moved_on), (true, true, false), "{axis:?}");
    }
}

/// Covers OUTPUT-022 and SCROLLBAR-013: the text goes to the place of the thumb, up to both ends, and tells the same place back.
#[test]
fn scroll_extent_when_the_text_is_scrolled_to_a_place_should_be_that_place() {
    for axis in [Axis::Vertical, Axis::Horizontal] {
        // Arrange
        let (lines, mut reading) = reading_from_the_top();

        for wanted in [0.5, 1.0, 0.0] {
            // Act
            let _scrolled = geometry().scroll_text(axis, ScrollMovement::To(wanted), &mut reading, &lines);

            // Assert
            let extent = geometry().scroll_extent(axis, &reading, &lines);
            assert!((extent.position - wanted).abs() < 0.02, "{axis:?}: {wanted}: {extent:?}");
            assert!(extent.visible_share > 0.0 && extent.visible_share < 1.0, "{axis:?}: {extent:?}");
        }
    }
}
