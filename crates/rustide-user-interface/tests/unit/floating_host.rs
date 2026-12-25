//! Unit tests for [`FloatingHost`] (DOCK-070).

use gpui::TestAppContext;

use super::FloatingHost;

#[test]
fn of_desktop_when_it_keeps_the_places_of_windows_to_itself_should_be_the_main_window() {
    for (desktop, expected) in [("Wayland", FloatingHost::MainWindow), ("X11", FloatingHost::OwnWindow), ("", FloatingHost::OwnWindow)] {
        // Act
        let host = FloatingHost::of_desktop(desktop);

        // Assert
        assert_eq!(host, expected, "case: {desktop:?}");
    }
}

#[test]
fn of_when_the_desktop_tells_the_places_of_windows_should_be_a_window_of_its_own() {
    // Arrange
    let context = TestAppContext::single();

    // Act
    let host = context.read(FloatingHost::of);

    // Assert
    assert_eq!(host, FloatingHost::OwnWindow);
}
