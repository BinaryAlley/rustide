//! Unit tests for [`FloatingPanelPlace`] (DOCK-070).

use gpui::{Pixels, Point, ResizeEdge, point, px, size};
use rustide_theme::Theme;

use super::FloatingPanelPlace;
use crate::FloatingBounds;

/// Returns the room of a main window that is `width` pixels wide and `height` high.
fn room(width: f32, height: f32) -> FloatingPanelPlace {
    FloatingPanelPlace::new(size(px(width), px(height)), &Theme::dark().metrics)
}

/// Returns the place with the left and upper edge, the width and the height `edges`.
const fn bounds([x, y, width, height]: [f32; 4]) -> FloatingBounds {
    FloatingBounds { x, y, width, height }
}

/// Returns a way of the pointer.
fn way(x: f32, y: f32) -> Point<Pixels> {
    point(px(x), px(y))
}

/// Covers DOCK-070: a panel is shown at its place, or moved inward and as large as there is room for.
#[test]
fn shown_when_there_is_less_room_should_move_the_panel_inward_and_shrink_it() {
    let metrics = Theme::dark().metrics;
    let bar = metrics.tool_window_title_height.get() + metrics.pane_border_width.get();
    let cases = [
        ("inside", [100.0, 50.0, 300.0, 200.0], [100.0, 50.0, 300.0, 200.0]),
        ("its lower part is outside", [100.0, 500.0, 300.0, 200.0], [100.0, 500.0, 300.0, 200.0]),
        ("left and above", [-50.0, -60.0, 300.0, 200.0], [0.0, 0.0, 300.0, 200.0]),
        ("right and below", [9_000.0, 9_000.0, 300.0, 200.0], [500.0, 600.0 - bar, 300.0, 200.0]),
        ("too large", [100.0, 50.0, 3_000.0, 2_000.0], [0.0, 50.0, 800.0, 600.0]),
    ];
    for (case, own, expected) in cases {
        // Arrange
        let place = room(800.0, 600.0);

        // Act
        let shown = place.shown(bounds(own));

        // Assert
        assert_eq!(shown, bounds(expected), "case: {case}");
    }
}

/// Covers DOCK-070: a move goes by whole pixels, and only as far as the title bar stays inside.
#[test]
fn moved_when_the_pointer_moves_should_go_with_it_as_far_as_there_is_room() {
    for (delta, expected) in [((20.4, -10.0), (120.0, 40.0)), ((-500.0, -500.0), (0.0, 0.0)), ((900.0, 0.0), (500.0, 50.0))] {
        // Arrange
        let from = bounds([100.0, 50.0, 300.0, 200.0]);

        // Act
        let moved = room(800.0, 600.0).moved(from, way(delta.0, delta.1));

        // Assert
        assert_eq!(moved, FloatingBounds { x: expected.0, y: expected.1, ..from }, "{delta:?}");
    }
}

/// Covers DOCK-070: each edge moves alone, the opposite one stays, and neither the least size nor the main window is passed.
#[test]
fn resized_when_an_edge_is_dragged_should_move_only_that_edge() {
    let metrics = Theme::dark().metrics;
    let (least_width, least_height) = (metrics.floating_panel_smallest_width.get(), metrics.slid_out_smallest_size.get());
    let cases = [
        (ResizeEdge::Left, (30.0, 9.0), [130.0, 50.0, 270.0, 200.0]),
        (ResizeEdge::Left, (-900.0, 0.0), [0.0, 50.0, 400.0, 200.0]),
        (ResizeEdge::Left, (900.0, 0.0), [400.0 - least_width, 50.0, least_width, 200.0]),
        (ResizeEdge::Right, (900.0, 0.0), [100.0, 50.0, 700.0, 200.0]),
        (ResizeEdge::Right, (-900.0, 0.0), [100.0, 50.0, least_width, 200.0]),
        (ResizeEdge::Top, (0.0, -900.0), [100.0, 0.0, 300.0, 250.0]),
        (ResizeEdge::Top, (0.0, 900.0), [100.0, 250.0 - least_height, 300.0, least_height]),
        (ResizeEdge::Bottom, (0.0, 900.0), [100.0, 50.0, 300.0, 600.0]),
        (ResizeEdge::Bottom, (0.0, -900.0), [100.0, 50.0, 300.0, least_height]),
        (ResizeEdge::BottomRight, (10.0, 20.0), [100.0, 50.0, 310.0, 220.0]),
        (ResizeEdge::TopLeft, (10.0, 20.0), [110.0, 70.0, 290.0, 180.0]),
        (ResizeEdge::TopRight, (10.0, 20.0), [100.0, 70.0, 310.0, 180.0]),
        (ResizeEdge::BottomLeft, (10.0, 20.0), [110.0, 50.0, 290.0, 220.0]),
    ];
    for (edge, (x, y), expected) in cases {
        // Arrange
        let from = bounds([100.0, 50.0, 300.0, 200.0]);

        // Act
        let resized = room(800.0, 600.0).resized(from, edge, way(x, y));

        // Assert
        assert_eq!(resized, bounds(expected), "{edge:?} by {x}, {y}");
    }
}

/// Covers DOCK-070: where the title bar ends below the main window, the upper edge cannot be dragged there.
#[test]
fn resized_when_the_panel_reaches_below_the_main_window_should_keep_the_title_bar_inside() {
    // Arrange
    let from = bounds([100.0, 500.0, 300.0, 400.0]);

    // Act
    let resized = room(800.0, 600.0).resized(from, ResizeEdge::Top, way(0.0, 300.0));

    // Assert
    assert!(resized.y > from.y && resized.y + Theme::dark().metrics.tool_window_title_height.get() < 600.0, "{resized:?}");
    assert!((resized.y + resized.height - 900.0).abs() < 0.01, "{resized:?}");
}

/// Covers DOCK-070: in every main window the title bar of every panel is inside, and what is shown is shown there again.
#[test]
fn shown_when_given_any_place_should_be_inside_and_stay_there_when_asked_again() {
    for own in [[-1e6, -1e6, 1.0, 1.0], [1e6, 1e6, 1e6, 1e6], [30.0, 20.0, 90.0, 5_000.0], [0.0, 0.0, 300.0, 200.0]] {
        for (width, height) in [(0.0, 0.0), (40.0, 10.0), (110.0, 60.0), (1_920.0, 1_080.0)] {
            // Arrange
            let place = room(width, height);

            // Act
            let shown = place.shown(bounds(own));

            // Assert
            let is_inside = shown.x >= 0.0 && shown.y >= 0.0 && shown.x + shown.width <= width && shown.y <= height && shown.height <= height;
            assert!(is_inside, "{own:?} in {width} x {height}: {shown:?}");
            assert_eq!(place.shown(shown), shown, "{own:?} in {width} x {height}");
        }
    }
}
