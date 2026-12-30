//! Unit tests for where the box with the references goes (REFHINT-053).

use gpui::{Pixels, px, size};
use rustide_theme::Theme;

use super::list_height;
use crate::hint_box_frame::{BoxPlace, HintPlace, box_place};

/// Returns the place of a hint 100 px wide whose line begins at `left` and `top`.
fn hint_at(left: f32, top: f32) -> HintPlace {
    HintPlace { left: px(left), middle: px(left + 50.0), top: px(top), bottom: px(top + 13.0) }
}

/// Returns where the box with `row_count` rows goes for the hint `hint` in a window 1,200 px wide and 800 px high.
fn place_for(hint: HintPlace, row_count: usize) -> BoxPlace {
    let theme = Theme::dark();
    box_place(hint, list_height(row_count, &theme), size(px(1_200.0), px(800.0)), &theme)
}

/// Returns where the tip of the pointer of `place` is in the window.
fn tip(place: BoxPlace) -> Pixels {
    place.bounds.left() + place.pointer
}

/// Covers REFHINT-053: above the hint with the pointer between them, and below it where there is no room above.
#[test]
fn box_place_when_there_is_no_room_above_should_be_below_the_hint() {
    // Arrange
    let (low, high) = (hint_at(300.0, 500.0), hint_at(300.0, 20.0));

    // Act
    let (above, below) = (place_for(low, 7), place_for(high, 7));

    // Assert
    assert!(above.is_above && above.bounds.bottom() < low.top, "{above:?}");
    assert!(!below.is_above && below.bounds.top() > high.bottom, "{below:?}");
    assert_eq!((tip(above), tip(below)), (low.middle, high.middle));
    assert!(above.bounds.left() < low.left, "the box begins left of the hint");
}

/// Covers REFHINT-053: the box grows up to seven rows, and has room for one line when it has none.
#[test]
fn box_place_when_there_are_more_rows_should_grow_up_to_seven() {
    // Arrange
    let hint = hint_at(300.0, 500.0);

    // Act
    let heights = [0, 1, 2, 7, 8, 100_000].map(|count| place_for(hint, count).bounds.size.height);

    // Assert
    let [none, one, two, seven, eight, many] = heights;
    assert_eq!((none, seven, seven), (one, eight, many));
    assert!(one < two && two < seven, "{heights:?}");
}

/// Covers REFHINT-053: the box stays in the window, and its pointer between its corners.
#[test]
fn box_place_when_the_hint_is_at_an_edge_should_stay_in_the_window() {
    for (left, room) in [(-400.0, 1_200.0), (0.0, 1_200.0), (1_150.0, 1_200.0), (5_000.0, 1_200.0), (100.0, 300.0)] {
        // Act
        let place = box_place(hint_at(left, 400.0), list_height(3, &Theme::dark()), size(px(room), px(800.0)), &Theme::dark());

        // Assert
        assert!(place.bounds.left() >= px(0.0) && place.bounds.right() <= px(room), "{left} in {room}: {place:?}");
        assert!(place.pointer > px(0.0) && place.pointer < place.bounds.size.width, "{left} in {room}: {place:?}");
    }
}
