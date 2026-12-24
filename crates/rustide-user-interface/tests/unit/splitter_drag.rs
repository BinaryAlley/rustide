//! Unit tests for a splitter that is dragged (DOCK-019, DOCK-060).

use gpui::{point, px};

use super::{SizeLimits, SplitterDrag};
use crate::SplitAxis;

/// The limits in most tests.
const LIMITS: SizeLimits = SizeLimits { least: 30.0, greatest: 700.0 };

/// Covers DOCK-019: the new size follows the pointer along the axis by whole pixels, up to the limits, and the line is as far from the splitter as the size
/// changes, on the side where the pointer is.
#[test]
fn moved_when_the_pointer_moves_should_change_the_size_within_the_limits() {
    let cases = [
        ("right, before the splitter", SplitAxis::Row, true, (40.0, 7.0), Some((340.0, 40.0))),
        ("right, after the splitter", SplitAxis::Row, false, (40.0, 7.0), Some((260.0, 40.0))),
        ("down, before the splitter", SplitAxis::Column, true, (7.0, 40.4), Some((340.0, 40.0))),
        ("up, after the splitter", SplitAxis::Column, false, (7.0, -40.0), Some((340.0, -40.0))),
        ("across the axis only", SplitAxis::Row, true, (0.4, 90.0), None),
        ("below the least size", SplitAxis::Row, true, (-5_000.0, 0.0), Some((30.0, -270.0))),
        ("above the greatest size", SplitAxis::Row, false, (-5_000.0, 0.0), Some((700.0, -400.0))),
    ];
    for (case, axis, comes_first, (x, y), expected) in cases {
        // Arrange
        let start = point(px(500.0), px(400.0));
        let drag = SplitterDrag::new(axis, comes_first, start, 300.0, LIMITS);

        // Act
        let moved = drag.moved(start + point(px(x), px(y)));

        // Assert
        assert_eq!(moved.new_size().zip(moved.line_offset()), expected, "{case}");
    }
}

/// Covers DOCK-019: a splitter that is back where it was pressed resizes nothing, and neither does one without room between the limits.
#[test]
fn moved_when_nothing_can_change_should_keep_the_size() {
    // Arrange
    let start = point(px(500.0), px(400.0));
    let away = start + point(px(50.0), px(0.0));
    let with_room = SplitterDrag::new(SplitAxis::Row, true, start, 300.0, LIMITS);
    let without_room = SplitterDrag::new(SplitAxis::Row, true, start, 20.0, SizeLimits { least: 30.0, greatest: 10.0 });

    // Act
    let (back, stuck) = (with_room.moved(away).moved(start), without_room.moved(away));

    // Assert
    assert_eq!((back, back.new_size(), back.line_offset()), (with_room, None, None));
    assert_eq!((stuck.new_size(), stuck.line_offset()), (None, None));
}
