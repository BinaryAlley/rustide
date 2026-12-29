//! Unit tests for [`ScrolledPage`](crate::scrolled_page::ScrolledPage).

use gpui::{Bounds, point, px, size};

use crate::scrolled_page::way_into_view;

/// Covers MEMPROF-009 and MEMPROF-049: a part moves only as far as it must to be seen.
#[test]
fn way_into_view_when_parts_are_at_different_places_should_move_them_as_little_as_needed() {
    // Arrange
    let place = |top: f32, height: f32| Bounds::new(point(px(0.0), px(top)), size(px(50.0), px(height)));
    let room = place(100.0, 200.0);
    let cases = [
        ("inside", place(150.0, 50.0), 0.0),
        ("at the lower edge", place(250.0, 50.0), 0.0),
        ("above", place(80.0, 50.0), 20.0),
        ("below", place(290.0, 50.0), -40.0),
        ("higher than the room", place(150.0, 300.0), -50.0),
    ];

    for (case, part, expected) in cases {
        // Act
        let way = way_into_view(room, part);

        // Assert
        assert_eq!(way, px(expected), "case: {case}");
    }
}
