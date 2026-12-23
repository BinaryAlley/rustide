//! Unit tests for where a drag puts the divider of a split editor.

use gpui::px;

use crate::split_drag::share_at;

/// The top and the height of the room of both panes in the tests: from 100 px below the top of the window, with 400 px for the panes beside a divider of 6.
const AREA: (f32, f32) = (100.0, 406.0);

/// The height of the divider in the tests.
const SPLITTER: f32 = 6.0;

/// Returns the share when the top edge of the divider is `divider_top` below the top of the window, in the room of the tests.
fn share_in_room(divider_top: f32) -> Option<f32> {
    share_at(px(divider_top), (px(AREA.0), px(AREA.1)), SPLITTER)
}

/// Covers SPLIT-016: inside the room the divider follows the pointer, however little of a pane that leaves.
#[test]
fn share_at_when_the_divider_is_inside_the_room_should_return_the_part_above_it() {
    let cases = [(300.0, 0.5), (200.0, 0.25), (400.0, 0.75), (140.0, 0.1), (460.0, 0.9), (101.0, 0.0025), (499.0, 0.9975)];

    for (divider_top, expected) in cases {
        // Act
        let share = share_in_room(divider_top);

        // Assert
        assert_eq!(share, Some(expected), "case: {divider_top}");
    }
}

/// Covers SPLIT-016 and SPLIT-020: at an edge and beyond it the divider stays at the edge, with a share that the command still takes.
#[test]
fn share_at_when_the_divider_is_at_an_edge_or_beyond_should_leave_the_pane_there_no_height() {
    let cases = [(100.0, true), (-500.0, true), (500.0, false), (506.0, false), (9_000.0, false)];

    for (divider_top, is_at_the_top) in cases {
        // Act
        let share = share_in_room(divider_top);

        // Assert
        let left = share.map(|upper| if is_at_the_top { upper } else { 1.0 - upper });
        assert!(left.is_some_and(|part| part > 0.0 && part * 400.0 < 0.01), "case: {divider_top}: {share:?}");
    }
}

/// Covers SPLIT-016: in a low editor the divider follows the pointer as everywhere else, and without any room there is no share.
#[test]
fn share_at_when_the_editor_is_low_should_follow_the_pointer_or_return_nothing_without_room() {
    let cases = [(86.0, Some(0.25)), (46.0, Some(0.5)), (6.0, None), (2.0, None), (0.0, None)];

    for (height, expected) in cases {
        // Act
        let share = share_at(px(120.0), (px(100.0), px(height)), SPLITTER);

        // Assert
        assert_eq!(share, expected, "case: {height}");
    }
}
