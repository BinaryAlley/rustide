//! Unit tests for how the status bar divides its room (MAINWIN-047, MAINWIN-048).

use gpui::{Pixels, px};
use rustide_theme::Theme;

use crate::{
    DebugPhase, StatusBarSide,
    status_bar::{ItemSize, fill_of, items_without_room, room_of_message, running_room},
};

/// The space after what runs is for looks, so it gives way before the message gets less than its smallest width, but never below the least space.
#[test]
fn running_room_when_a_wide_window_is_crowded_should_narrow_the_space_after_what_runs() {
    // Arrange
    let metrics = Theme::dark().metrics;
    let window_width = px(metrics.status_bar_running_wide_window.get());
    let [wide, smallest] = [metrics.status_bar_running_gap, metrics.status_bar_running_smallest_gap].map(|gap| px(gap.get()));
    let running_width = px(150.0);
    let room_for_both = window_width - room_of_message(&metrics) - running_width;
    let cases = [(wide, wide), (wide - px(1.0), wide - px(1.0)), (smallest, smallest), (px(0.0), smallest)];

    for (left_over, expected) in cases {
        // Act
        let room = running_room(&metrics, window_width, room_for_both - left_over, &[("build", running_width)]);

        // Assert
        assert_eq!((room.first_gap, room.smallest_gap), (expected, smallest), "{left_over:?} left over");
    }
}

/// The space after what runs is needed only while something of it is shown.
#[test]
fn items_without_room_when_what_runs_leaves_should_give_its_space_to_the_others() {
    // Arrange
    let item = |side, priority| ItemSize { side, width: px(100.0), priority };
    let items = [item(StatusBarSide::Running, Some(1)), item(StatusBarSide::Right, Some(2)), item(StatusBarSide::Right, None)];
    let cases: [(Pixels, &[usize]); 5] = [(px(308.0), &[]), (px(307.0), &[0]), (px(200.0), &[0]), (px(199.0), &[0, 1]), (px(-1.0), &[0, 1])];

    for (room, expected) in cases {
        // Act
        let without_room = items_without_room(&items, room, px(8.0));

        // Assert
        assert_eq!(without_room, expected, "{room:?}");
    }
}

/// Covers DEBUGRUN-002: the status bar has the color of a debugging session from the beginning of the session to its end, and its own otherwise.
#[test]
fn fill_of_when_asked_in_each_phase_should_be_the_color_of_a_session_only_during_one() {
    // Arrange
    let colors = Theme::dark().colors;
    let phases = [DebugPhase::Stopped, DebugPhase::Starting, DebugPhase::Running, DebugPhase::Paused];

    // Act
    let fills = phases.map(|phase| fill_of(&colors, phase));

    // Assert
    let of_session = colors.status_bar_debugging_fill;
    assert_eq!(fills, [colors.status_bar_fill, of_session, of_session, of_session]);
    assert_ne!(of_session, colors.status_bar_fill);
}
