//! Unit tests for the title bar of floating windows. That X11 then moves the window can only be seen there.

use super::{FramePlace, is_move_asked_for, moves_by_press};

/// Covers DOCK-071: the title bar of a window that was a panel asks the desktop for the move, whichever that is. One that is docked, slid out or a panel never
/// does.
#[test]
fn moves_by_press_when_the_frame_is_somewhere_should_be_so_for_windows_of_the_desktop_only() {
    let places = [
        (FramePlace::Undocked, "Wayland", true),
        (FramePlace::Undocked, "", true),
        (FramePlace::Floating, "X11", true),
        (FramePlace::Floating, "", false),
        (FramePlace::Panel, "X11", false),
        (FramePlace::Panel, "Wayland", false),
        (FramePlace::Docked, "X11", false),
        (FramePlace::SlidOut, "X11", false),
    ];
    for (place, desktop, expected) in places {
        // Act
        let moves = moves_by_press(place, desktop);

        // Assert
        assert_eq!(moves, expected, "case: {place:?} on {desktop:?}");
    }
}

/// Covers DOCK-010 and DOCK-026 for a floating window under X11.
#[test]
fn is_move_asked_for_when_the_desktop_is_not_x11_should_be_false() {
    for (desktop, expected) in [("X11", true), ("Wayland", false), ("", false)] {
        // Act
        let is_asked_for = is_move_asked_for(desktop);

        // Assert
        assert_eq!(is_asked_for, expected, "case: {desktop:?}");
    }
}
