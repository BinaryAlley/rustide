//! How many physical pixels a logical one has on each monitor.

#[cfg(windows)]
use std::ptr;

#[cfg(windows)]
use windows_sys::Win32::UI::{
    HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
    WindowsAndMessaging::USER_DEFAULT_SCREEN_DPI,
};

/// Returns how many physical pixels one logical pixel has on the monitor `monitor`, which is the system's own handle of it, or `None` when the system knows no
/// such monitor.
#[cfg(windows)]
pub fn monitor_scale_factor(monitor: u64) -> Option<f32> {
    let [is, unscaled] = [monitor_dpi(monitor)?, USER_DEFAULT_SCREEN_DPI].map(|dots| u16::try_from(dots).map(f32::from));
    Some(is.ok()? / unscaled.ok()?)
}

/// Returns how many pixels an inch has on the monitor `monitor` as far as programs go, or `None` when the system knows no such monitor.
#[cfg(windows)]
pub(crate) fn monitor_dpi(monitor: u64) -> Option<u32> {
    let handle = ptr::with_exposed_provenance_mut(usize::try_from(monitor).ok()?);
    let (mut horizontal, mut vertical) = (0_u32, 0_u32);
    #[expect(unsafe_code, reason = "asking how a monitor is scaled is a call into shcore, which Rust can only make as unsafe code")]
    // SAFETY: both numbers live until the call returns, and a handle that is no monitor makes the call fail.
    let result = unsafe { GetDpiForMonitor(handle, MDT_EFFECTIVE_DPI, &raw mut horizontal, &raw mut vertical) };
    (result >= 0).then_some(horizontal)
}

/// Returns `None`: on this system all monitors count in the same logical pixels, as far as Rustide knows.
#[cfg(not(windows))]
pub const fn monitor_scale_factor(_monitor: u64) -> Option<f32> {
    None
}

#[cfg(all(test, windows))]
#[path = "../tests/unit/monitor_scale_factor.rs"]
mod tests;
