//! The operating system's caret blink time.

use std::time::Duration;

/// How long a caret stays shown, and then hidden, where the operating system has no setting for it.
const DEFAULT_CARET_BLINK_INTERVAL: Duration = Duration::from_millis(530);

/// Returns the blink interval for the blink time `milliseconds` that Windows reports: `u32::MAX` when blinking is
/// turned off, and 0 when it could not tell.
#[cfg_attr(not(any(windows, test)), expect(dead_code, reason = "only the Windows build reads the blink time; the tests check it on every platform"))]
pub(crate) fn interval_from_windows(milliseconds: u32) -> Option<Duration> {
    match milliseconds {
        u32::MAX => None,
        0 => Some(DEFAULT_CARET_BLINK_INTERVAL),
        _ => Some(Duration::from_millis(u64::from(milliseconds))),
    }
}

/// Returns how long a blinking caret stays shown, and then hidden, as the user set it in Windows, or `None` when the
/// user turned blinking off.
#[cfg(windows)]
#[expect(unsafe_code, reason = "reading the caret blink time is a call into user32, which Rust can only make as unsafe code")]
pub fn caret_blink_interval() -> Option<Duration> {
    use windows_sys::Win32::UI::WindowsAndMessaging::GetCaretBlinkTime;

    // SAFETY: GetCaretBlinkTime takes no arguments, touches no memory of ours and can be called from any thread.
    let milliseconds = unsafe { GetCaretBlinkTime() };
    interval_from_windows(milliseconds)
}

/// Returns how long a blinking caret stays shown, and then hidden: the usual 530 ms, as this operating system gives
/// the frontend no setting for it.
#[cfg(not(windows))]
pub const fn caret_blink_interval() -> Option<Duration> {
    Some(DEFAULT_CARET_BLINK_INTERVAL)
}

#[cfg(test)]
#[path = "../tests/unit/caret_blink.rs"]
mod tests;
