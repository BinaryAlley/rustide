//! Unit tests for [`monitor_scale_factor`].

use windows_sys::Win32::{
    Foundation::POINT,
    Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint},
};

use crate::monitor_scale_factor;

#[test]
fn monitor_scale_factor_when_the_monitor_is_there_should_be_at_least_one() {
    // Arrange
    #[expect(unsafe_code, reason = "asking for a monitor is a call into user32, which Rust can only make as unsafe code")]
    // SAFETY: the call takes numbers only.
    let monitor = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    let handle = u64::try_from(monitor.expose_provenance()).expect("a handle has at most 64 bits");

    // Act
    let scale_factor = monitor_scale_factor(handle);

    // Assert
    assert!(scale_factor.is_some_and(|factor| factor >= 1.0), "{scale_factor:?}");
}

#[test]
fn monitor_scale_factor_when_there_is_no_such_monitor_should_give_none() {
    // Act
    let scale_factors = [0, 1, u64::MAX].map(monitor_scale_factor);

    // Assert
    assert_eq!(scale_factors, [None; 3]);
}
