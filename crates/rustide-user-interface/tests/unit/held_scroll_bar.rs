//! Unit tests for [`HeldScrollBar`].

use gpui::{Axis, Bounds, Pixels, Point, point, px, size};

use super::HeldScrollBar;
use crate::{ScrollBarSizes, ScrollDirection, ScrollExtent, ScrollMovement};

/// The sizes of the bars, whose arrows take 20 pixels each.
const SIZES: ScrollBarSizes = ScrollBarSizes { width: 20.0, thumb_width: 10.0, minimum_thumb: 20.0, arrow_length: 6.0, arrow_breadth: 10.0, arrow_inset: 7.0 };

/// Half of the way, with a tenth in view, so that the thumb is 20 pixels long and begins 90 pixels behind the arrow.
const HALF: ScrollExtent = ScrollExtent { position: 0.5, visible_share: 0.1 };

/// Both directions.
const AXES: [Axis; 2] = [Axis::Vertical, Axis::Horizontal];

/// Returns the place of a bar along `axis`, 240 pixels long.
fn place(axis: Axis) -> Bounds<Pixels> {
    let extent = match axis {
        Axis::Vertical => size(px(20.0), px(240.0)),
        Axis::Horizontal => size(px(240.0), px(20.0)),
    };
    Bounds::new(point(px(100.0), px(50.0)), extent)
}

/// Returns the place in the window `along` pixels from the start of the bar and `across` it.
fn at(axis: Axis, along: f32, across: f32) -> Point<Pixels> {
    let inside = match axis {
        Axis::Vertical => point(px(across), px(along)),
        Axis::Horizontal => point(px(along), px(across)),
    };
    place(axis).origin + inside
}

/// Returns the bar pressed `along` pixels from its start.
fn pressed(axis: Axis, along: f32) -> HeldScrollBar {
    HeldScrollBar::pressed(at(axis, along, 10.0), place(axis), axis, SIZES, HALF)
}

/// Covers SCROLLBAR-010, SCROLLBAR-011 and SCROLLBAR-013: an arrow asks for a step, the track for a page towards the press, the thumb for nothing yet.
#[test]
fn first_movement_when_a_part_is_pressed_should_be_what_that_part_does() {
    let cases = [
        (0.0, Some(ScrollMovement::Step(ScrollDirection::Back))),
        (19.0, Some(ScrollMovement::Step(ScrollDirection::Back))),
        (20.0, Some(ScrollMovement::Page(ScrollDirection::Back))),
        (109.0, Some(ScrollMovement::Page(ScrollDirection::Back))),
        (110.0, None),
        (130.0, None),
        (131.0, Some(ScrollMovement::Page(ScrollDirection::Onward))),
        (219.0, Some(ScrollMovement::Page(ScrollDirection::Onward))),
        (220.0, Some(ScrollMovement::Step(ScrollDirection::Onward))),
        (239.0, Some(ScrollMovement::Step(ScrollDirection::Onward))),
    ];
    for axis in AXES {
        for (along, expected) in cases {
            assert_eq!(pressed(axis, along).first_movement(), expected, "{axis:?}: {along}");
        }
    }
}

/// Covers SCROLLBAR-012: an arrow that is held rests while the pointer is off it, and goes on when it comes back.
#[test]
fn next_movement_when_the_pointer_leaves_the_arrow_should_rest_until_it_is_back() {
    for axis in AXES {
        // Arrange
        let mut held = pressed(axis, 230.0);
        let step = Some(ScrollMovement::Step(ScrollDirection::Onward));

        for (along, across, expected) in
            [(230.0, 10.0, step), (210.0, 10.0, None), (230.0, 10.0, step), (230.0, 40.0, None), (10.0, 10.0, None), (225.0, 5.0, step)]
        {
            // Act
            let followed = held.follow(at(axis, along, across), Some(HALF));

            // Assert
            assert_eq!((followed, held.next_movement(HALF)), (None, expected), "{axis:?}: {along}, {across}");
        }
    }
}

/// Covers SCROLLBAR-012: paging rests once the thumb has come to the pointer, never turns around, and goes on when the pointer moves further.
#[test]
fn next_movement_when_the_thumb_reaches_the_pointer_should_rest() {
    for axis in AXES {
        // Arrange
        let mut held = pressed(axis, 180.0);
        let page = Some(ScrollMovement::Page(ScrollDirection::Onward));
        let at_the_end = ScrollExtent { position: 1.0, ..HALF };
        let near = ScrollExtent { position: 0.8, ..HALF };

        // Act
        let on_the_way = held.next_movement(HALF);
        let [reached, passed] = [near, at_the_end].map(|extent| held.next_movement(extent));
        let followed = held.follow(at(axis, 210.0, 10.0), Some(near));
        let further = held.next_movement(near);
        let _followed = held.follow(at(axis, 40.0, 10.0), Some(near));
        let behind = held.next_movement(near);

        // Assert
        assert_eq!((on_the_way, reached, passed), (page, None, None), "{axis:?}");
        assert_eq!((followed, further, behind), (None, page, None), "{axis:?}");
    }
}

/// Covers SCROLLBAR-013: the thumb follows the pointer from where it was grabbed, also beside the bar, and stops at both ends.
#[test]
fn follow_when_the_thumb_is_held_should_ask_for_the_place_of_the_pointer() {
    for axis in AXES {
        // Arrange
        let mut held = pressed(axis, 115.0);
        let cases = [(115.0, 0.5), (115.0 - 45.0, 0.25), (115.0 + 90.0, 1.0), (1_000.0, 1.0), (-1_000.0, 0.0)];

        for (along, expected) in cases {
            for across in [10.0, -300.0, 300.0] {
                // Act
                let followed = held.follow(at(axis, along, across), Some(HALF));

                // Assert
                let Some(ScrollMovement::To(position)) = followed else { panic!("{axis:?}: {along}: {followed:?}") };
                assert!((position - expected).abs() < 0.001, "{axis:?}: {along}, {across}: {position}");
            }
        }
        assert_eq!((held.next_movement(HALF), held.follow(at(axis, 200.0, 10.0), None)), (None, None), "nothing is repeated, and nothing moves what fits");
    }
}
