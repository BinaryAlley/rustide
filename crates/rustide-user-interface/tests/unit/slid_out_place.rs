//! Unit tests for the place of a tool window that is slid into view (DOCK-060).

use gpui::{Pixels, Size, point, px, size};
use rustide_theme::Theme;

use super::SlidOutPlace;
use crate::{DockSide, splitter_drag::SplitterDrag};

/// The area of the panes in most tests.
const AREA: Size<Pixels> = size(px(1_000.0), px(600.0));

/// Creates the place at `side` in an area of `area` with a strip at that side only.
fn place(side: DockSide, area: Size<Pixels>) -> SlidOutPlace {
    SlidOutPlace::new(side, area, |edge| edge == side, &Theme::dark().metrics)
}

/// Covers DOCK-060: a window that nobody has resized takes the share of a pane at the side, one that somebody has resized its own size, each within the limits.
#[test]
fn shown_size_when_given_an_own_size_should_be_that_within_the_limits() {
    for (side, room, greatest) in
        [(DockSide::Left, 1_000.0_f32, 986.0_f32), (DockSide::Right, 1_000.0, 989.0), (DockSide::Top, 600.0, 589.0), (DockSide::Bottom, 600.0, 589.0)]
    {
        // Arrange
        let place = place(side, AREA);
        let usual = (room * Theme::dark().metrics.side_pane_width_fraction).round();
        let cases = [(None, usual), (Some(300.0), 300.0), (Some(1.0), 27.0), (Some(27.0), 27.0), (Some(greatest), greatest), (Some(9_000.0), greatest)];

        for (own, expected) in cases {
            // Act
            let shown = place.shown_size(own);

            // Assert
            assert!((shown - expected).abs() < 0.01, "{side:?}, {own:?}: {shown}, not {expected}");
        }
    }
}

/// Covers DOCK-060: without room for more, also without any, a window has the least size.
#[test]
fn shown_size_when_there_is_no_room_should_be_the_least_size() {
    for side in DockSide::ALL {
        for length in [0.0, 10.0, 38.0] {
            // Arrange
            let place = place(side, size(px(length), px(length)));

            // Act
            let sizes = [None, Some(300.0)].map(|own| place.shown_size(own));

            // Assert
            assert_eq!(sizes.map(f32::to_bits), [27.0_f32, 27.0].map(f32::to_bits), "{side:?} in {length}");
        }
    }
}

/// Covers DOCK-060: a window grows with a move toward the documents, by whole pixels, and a move along its edge or of less than half a pixel changes nothing.
#[test]
fn limits_when_the_splitter_is_dragged_should_let_the_window_grow_toward_the_documents() {
    let cases = [
        (DockSide::Left, 40.0, 7.0, 340.0_f32),
        (DockSide::Right, 40.0, 7.0, 260.0),
        (DockSide::Top, 7.0, 40.0, 340.0),
        (DockSide::Bottom, 7.0, 40.0, 260.0),
        (DockSide::Left, 40.4, 0.0, 340.0),
        (DockSide::Left, 0.3, 90.0, 300.0),
        (DockSide::Bottom, 90.0, 0.0, 300.0),
        (DockSide::Left, -5_000.0, 0.0, 27.0),
        (DockSide::Left, 5_000.0, 0.0, 986.0),
    ];
    for (side, x, y, expected) in cases {
        // Arrange
        let start = point(px(0.0), px(0.0));

        // Act
        let drag = SplitterDrag::new(side.axis(), side.comes_first(), start, 300.0, place(side, AREA).limits()).moved(point(px(x), px(y)));

        // Assert
        let dragged = drag.new_size().unwrap_or(300.0);
        assert!((dragged - expected).abs() < 0.01, "{side:?} by {x}, {y}: {dragged}, not {expected}");
    }
}
