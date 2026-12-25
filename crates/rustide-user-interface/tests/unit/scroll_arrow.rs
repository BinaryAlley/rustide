//! Unit tests for [`ScrollArrow`].

use gpui::{Bounds, Pixels, point, px, size};
use rustide_theme::Theme;

use super::ScrollArrow;

/// All arrows.
const ALL: [ScrollArrow; 4] = [ScrollArrow::Up, ScrollArrow::Down, ScrollArrow::Left, ScrollArrow::Right];

/// Returns a room `width` by `height` somewhere in a window.
fn room(width: f32, height: f32) -> Bounds<Pixels> {
    Bounds::new(point(px(100.0), px(50.0)), size(px(width), px(height)))
}

/// Covers EDITOR-036 and EDITOR-039: each triangle is in the middle of its room, as long and as broad as asked, with one corner where it points.
#[test]
fn corners_when_the_triangle_fits_should_point_to_the_end_of_the_bar() {
    for arrow in ALL {
        // Arrange
        let is_vertical = matches!(arrow, ScrollArrow::Up | ScrollArrow::Down);
        let place = room(20.0, 20.0);

        // Act
        let corners = arrow.corners(place, 5.0, 9.0).expect("it fits");

        // Assert
        let along = corners.map(|corner| f32::from(if is_vertical { corner.y } else { corner.x }));
        let across = corners.map(|corner| f32::from(if is_vertical { corner.x } else { corner.y }));
        let (start, end) = (along.into_iter().fold(f32::MAX, f32::min), along.into_iter().fold(f32::MIN, f32::max));
        let (first, last) = (across.into_iter().fold(f32::MAX, f32::min), across.into_iter().fold(f32::MIN, f32::max));
        let center = f32::from(if is_vertical { place.center().y } else { place.center().x });
        let tip = if matches!(arrow, ScrollArrow::Up | ScrollArrow::Left) { start } else { end };
        assert!((end - start - 5.0).abs() < 0.01 && (last - first - 9.0).abs() < 0.01, "{arrow:?}: {corners:?}");
        assert!((f32::midpoint(start, end) - center).abs() < 0.01, "{arrow:?}: {corners:?}");
        assert_eq!(along.into_iter().filter(|corner| (corner - tip).abs() < 0.01).count(), 1, "{arrow:?} has one corner where it points: {corners:?}");
    }
}

/// Covers EDITOR-036: a triangle that does not fit is not drawn at all.
#[test]
fn corners_when_the_room_is_too_small_should_be_none() {
    for arrow in ALL {
        for (along, across, fits) in [(5.0, 9.0, true), (4.9, 9.0, false), (5.0, 8.9, false), (0.0, 0.0, false)] {
            // Arrange
            let is_vertical = matches!(arrow, ScrollArrow::Up | ScrollArrow::Down);
            let place = if is_vertical { room(across, along) } else { room(along, across) };

            // Act
            let corners = arrow.corners(place, 5.0, 9.0);

            // Assert
            assert_eq!(corners.is_some(), fits, "{arrow:?} in {along} by {across}");
        }
    }
}

/// Covers EDITOR-036: the room of an arrow holds its triangle, with as much on one side of it as on the other.
#[test]
fn room_when_called_should_hold_the_triangle_and_its_distances() {
    // Arrange
    let metrics = Theme::dark().metrics;

    // Act
    let taken = ScrollArrow::room(&metrics);

    // Assert
    assert!(taken > metrics.scroll_arrow_length.get());
    assert!((taken - metrics.scroll_arrow_length.get() - 2.0 * metrics.scroll_arrow_inset.get()).abs() < 0.01);
}
