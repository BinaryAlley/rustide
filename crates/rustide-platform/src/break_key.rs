//! The name of the Break key.

/// Returns what gpui calls the Break key, which most keyboards have on the Pause key together with Ctrl. Windows knows the key only by the control character it
/// stands for.
#[cfg(windows)]
pub const fn break_key_name() -> &'static str {
    "\u{3}"
}

/// Returns what gpui calls the Break key, which most keyboards have on the Pause key together with Ctrl. The keyboards of a Mac have none.
#[cfg(not(windows))]
pub const fn break_key_name() -> &'static str {
    "break"
}
