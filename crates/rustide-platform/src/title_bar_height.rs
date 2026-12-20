//! How high the title bar is that the system draws.

#[cfg(windows)]
use windows_sys::Win32::{Foundation::RECT, UI::WindowsAndMessaging::WS_OVERLAPPEDWINDOW};

#[cfg(windows)]
use crate::{monitor_scale_factor, monitor_scale_factor::monitor_dpi, native_window::window_frame};

/// Returns how many logical pixels of the monitor `monitor`, which is the system's own handle of it, are above the content of a window with an ordinary frame,
/// or `None` when the system knows no such monitor.
#[cfg(windows)]
pub fn title_bar_height(monitor: u64) -> Option<f32> {
    let frame = window_frame(RECT::default(), WS_OVERLAPPEDWINDOW, 0, monitor_dpi(monitor)?).ok()?;
    let height = i16::try_from(-frame.top).map(f32::from).ok()?;
    Some(height / monitor_scale_factor(monitor)?)
}

/// Returns `None`: Rustide does not know on this system what is drawn around its windows.
#[cfg(not(windows))]
pub const fn title_bar_height(_monitor: u64) -> Option<f32> {
    None
}

#[cfg(all(test, windows))]
#[path = "../tests/unit/title_bar_height.rs"]
mod tests;
