//! Unit tests for [`ScrollAxis`].

use gpui::{Bounds, point, px, size};
use rustide_workspace::{OutputEntry, OutputLimits, OutputSnapshot, OutputText};

use crate::{OutputReading, OutputViewport, ScrollAxis, TextGeometry};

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

/// Covers OUTPUT-022: a press beside the thumb scrolls by a page towards it, there and back.
#[test]
fn scroll_towards_when_the_press_is_beside_the_thumb_should_scroll_by_a_page() {
    for axis in [ScrollAxis::Vertical, ScrollAxis::Horizontal] {
        // Arrange
        let (lines, mut reading) = reading_from_the_top();
        let place = |read: &OutputReading| (read.scroll(&lines).line, read.scroll(&lines).column);

        // Act
        axis.scroll_towards(150.0, &mut reading, &lines, &geometry());
        let there = place(&reading);
        axis.scroll_towards(0.0, &mut reading, &lines, &geometry());

        // Assert
        let expected = if axis == ScrollAxis::Vertical { (9, 0) } else { (0, 20) };
        assert_eq!((there, place(&reading)), (expected, (0, 0)), "{axis:?}");
    }
}

/// Covers OUTPUT-022: the thumb follows the pointer to both ends of the track, and is drawn where it was dragged to.
#[test]
fn drag_to_when_the_thumb_is_dragged_should_scroll_to_that_part_of_the_text() {
    for (axis, track) in [(ScrollAxis::Vertical, 200.0), (ScrollAxis::Horizontal, 160.0)] {
        // Arrange
        let (lines, mut reading) = reading_from_the_top();
        let half = track / 2.0;

        for start in [half, track, 0.0] {
            // Act
            axis.drag_to(start, &mut reading, &lines, &geometry());

            // Assert
            let thumb = axis.thumb(&reading, &lines, &geometry());
            let expected = start.min(track - thumb.length);
            assert!((thumb.start - expected).abs() < 4.0, "{axis:?}: {start}: {thumb:?}");
        }
    }
}

/// Covers OUTPUT-022: how far a place is along each bar is counted from the corner of the text area.
#[test]
fn along_when_a_place_is_in_the_window_should_count_from_the_start_of_the_track() {
    // Arrange
    let position = point(px(107.0), px(61.0));

    // Act
    let distances = [ScrollAxis::Vertical, ScrollAxis::Horizontal].map(|axis| axis.along(position, &geometry()));

    // Assert
    assert_eq!(distances, [11.0, 7.0]);
    assert_eq!(geometry().viewport(), OutputViewport { rows: 10.0, columns: 20 });
}
