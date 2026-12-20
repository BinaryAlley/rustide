//! Unit tests for [`title_bar_height`].

use windows_sys::Win32::{
    Foundation::POINT,
    Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint},
};

use crate::title_bar_height;

#[test]
fn title_bar_height_when_the_monitor_is_there_should_leave_room_for_a_line_of_text() {
    // Arrange
    #[expect(unsafe_code, reason = "asking for a monitor is a call into user32, which Rust can only make as unsafe code")]
    // SAFETY: the call takes numbers only.
    let monitor = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    let handle = u64::try_from(monitor.expose_provenance()).expect("a handle has at most 64 bits");

    // Act
    let height = title_bar_height(handle);

    // Assert
    assert!(height.is_some_and(|pixels| (12.0..200.0).contains(&pixels)), "{height:?}");
}

#[test]
fn title_bar_height_when_there_is_no_such_monitor_should_give_none() {
    // Act
    let heights = [0, 1, u64::MAX].map(title_bar_height);

    // Assert
    assert_eq!(heights, [None; 3]);
}
