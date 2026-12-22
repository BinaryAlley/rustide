//! Unit tests for where a drag puts the divider of a split editor.

use gpui::px;

use crate::split_drag::share_at;

/// The top and the height of the room of both panes in the tests: from 100 px below the top of the window, with 400 px for the panes beside a divider of 6.
const AREA: (f32, f32) = (100.0, 406.0);

/// The height of the divider in the tests.
const SPLITTER: f32 = 6.0;

/// The least height of a pane in the tests.
const LEAST: f32 = 40.0;

/// Returns the share when the top edge of the divider is `divider_top` below the top of the window, in the room of the tests.
fn share_in_room(divider_top: f32) -> Option<f32> {
    share_at(px(divider_top), (px(AREA.0), px(AREA.1)), SPLITTER, LEAST)
}

/// Covers SPLIT-016: between the least heights the divider follows the pointer.
#[test]
fn share_at_when_the_divider_is_between_the_least_heights_should_return_the_part_above_it() {
    let cases = [(300.0, 0.5), (200.0, 0.25), (400.0, 0.75), (140.0, 0.1), (460.0, 0.9)];

    for (divider_top, expected) in cases {
        // Act
        let share = share_in_room(divider_top);

        // Assert
        assert_eq!(share, Some(expected), "case: {divider_top}");
    }
}

/// Covers SPLIT-016: beyond the least heights the divider stays, so that no pane gets lower.
#[test]
fn share_at_when_a_pane_would_be_lower_than_the_least_height_should_keep_that_height() {
    let cases = [(139.0, 0.1), (100.0, 0.1), (-500.0, 0.1), (461.0, 0.9), (506.0, 0.9), (9_000.0, 0.9)];

    for (divider_top, expected) in cases {
        // Act
        let share = share_in_room(divider_top);

        // Assert
        assert_eq!(share, Some(expected), "case: {divider_top}");
    }
}

/// Covers SPLIT-016: where two panes of the least height do not fit, each gets half, and without any room there is no share.
#[test]
fn share_at_when_there_is_no_room_for_two_panes_should_return_half_or_nothing() {
    let cases = [(86.0, Some(0.5)), (60.0, Some(0.5)), (7.0, Some(0.5)), (6.0, None), (2.0, None), (0.0, None)];

    for (height, expected) in cases {
        // Act
        let share = share_at(px(120.0), (px(100.0), px(height)), SPLITTER, LEAST);

        // Assert
        assert_eq!(share, expected, "case: {height}");
    }
}
