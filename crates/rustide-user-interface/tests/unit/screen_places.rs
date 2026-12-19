//! Unit tests for the places in a window and on the screen (DOCK-055), [`position_in_window`] and [`rectangle_on_screen`].

use gpui::{Bounds, DevicePixels, Pixels, Point, point, px, size};

use super::{position_in_window, rectangle_on_screen};

/// Scale factors that Windows offers, and where the content of the main window begins on the screen: on the first monitor, and on one left of and above it.
const WINDOWS: [(f32, (i32, i32)); 8] =
    [(1.0, (0, 0)), (1.0, (-1920, -400)), (1.25, (100, 60)), (1.25, (-2400, 13)), (1.5, (2560, 0)), (1.75, (-7, -1)), (2.0, (3840, 217)), (3.0, (-11, 90))];

/// Returns whether `one` and `other` are the same place, apart from rounding.
fn is_near(one: Point<Pixels>, other: Point<Pixels>) -> bool {
    (one.x - other.x).abs() < px(0.01) && (one.y - other.y).abs() < px(0.01)
}

#[test]
fn position_in_window_when_the_window_is_scaled_should_count_its_logical_pixels_from_its_content() {
    // Arrange
    let cases = [
        ("the corner", (2560, 40), 1.5, point(px(0.0), px(0.0))),
        ("unscaled", (2660, 90), 1.0, point(px(100.0), px(50.0))),
        ("one and a half", (2710, 115), 1.5, point(px(100.0), px(50.0))),
        ("twice", (2760, 140), 2.0, point(px(100.0), px(50.0))),
        ("left of and above the window", (2460, 20), 2.0, point(px(-50.0), px(-10.0))),
    ];

    for (case, pointer, scale_factor, expected) in cases {
        // Act
        let position = position_in_window(pointer, (2560, 40), scale_factor);

        // Assert
        assert!(is_near(position, expected), "{case}: {position:?}");
    }
}

/// Only the scale factor of the main window counts: the window of the guides has its own pixels on every monitor, which are those of the screen.
#[test]
fn rectangle_on_screen_when_called_should_be_the_area_in_physical_pixels() {
    // Arrange
    let area = Bounds::new(point(px(6.0), px(80.0)), size(px(1000.0), px(600.0)));

    for (scale_factor, origin) in WINDOWS {
        // Act
        let rectangle = rectangle_on_screen(area, origin, scale_factor);

        // Assert
        let edges = [rectangle.left() - DevicePixels(origin.0), rectangle.top() - DevicePixels(origin.1), rectangle.size.width, rectangle.size.height];
        let expected = [6.0, 80.0, 1000.0, 600.0].map(|length: f32| length * scale_factor);
        for (edge, exact) in edges.into_iter().zip(expected) {
            assert!((f64::from(edge.0) - f64::from(exact)).abs() <= 1.0, "{scale_factor} at {origin:?}: {rectangle:?}, {expected:?}");
        }
    }
}

/// Covers DOCK-055: the pointer is on a target exactly where the target is drawn, whatever the scaling and the monitor are.
#[test]
fn position_in_window_when_the_pointer_is_on_a_corner_of_the_area_should_give_that_corner_back() {
    // Arrange
    let area = Bounds::new(point(px(6.0), px(81.0)), size(px(1003.0), px(601.0)));

    for (scale_factor, origin) in WINDOWS {
        let rectangle = rectangle_on_screen(area, origin, scale_factor);

        for (corner, expected) in [(rectangle.origin, area.origin), (rectangle.bottom_right(), area.bottom_right())] {
            // Act
            let position = position_in_window((corner.x.0, corner.y.0), origin, scale_factor);

            // Assert
            let slack = px(1.0 / scale_factor + 0.01);
            let is_there = (position.x - expected.x).abs() <= slack && (position.y - expected.y).abs() <= slack;
            assert!(is_there, "{scale_factor} at {origin:?}: {position:?} instead of {expected:?}");
        }
    }
}
