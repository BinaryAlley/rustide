//! Unit tests for the title bar of floating windows. That X11 then moves the window can only be seen there.

use super::is_move_asked_for;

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
