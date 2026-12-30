//! The [`held_keys`] function.

#[cfg(target_os = "macos")]
use objc2_app_kit::{NSEvent, NSEventModifierFlags};
#[cfg(windows)]
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VIRTUAL_KEY, VK_CONTROL, VK_SHIFT};

/// The keys that say what a drop of files does, as they are held at the moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HeldKeys {
    /// Whether Ctrl is held, or Cmd on macOS.
    pub is_command_held: bool,
    /// Whether Shift is held.
    pub is_shift_held: bool,
}

/// Returns which keys are held at the moment, whichever program has the keyboard. While files are dragged from another program, that one gets the keys, so
/// no event says so.
///
/// Returns `None` on Linux, where neither Wayland nor X11 through the toolkit tells a program about keys that another one gets.
#[cfg_attr(any(windows, target_os = "macos"), expect(clippy::unnecessary_wraps, reason = "Linux has no answer"))]
pub fn held_keys() -> Option<HeldKeys> {
    #[cfg(windows)]
    return Some(HeldKeys { is_command_held: is_held(VK_CONTROL), is_shift_held: is_held(VK_SHIFT) });
    #[cfg(target_os = "macos")]
    {
        let flags = NSEvent::modifierFlags_class();
        Some(HeldKeys { is_command_held: flags.contains(NSEventModifierFlags::Command), is_shift_held: flags.contains(NSEventModifierFlags::Shift) })
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    None
}

/// Returns whether `key` is held at the moment.
#[cfg(windows)]
fn is_held(key: VIRTUAL_KEY) -> bool {
    #[expect(unsafe_code, reason = "asking for a key is a call into user32, which Rust can only make as unsafe code")]
    // SAFETY: the call takes a number only.
    let state = unsafe { GetAsyncKeyState(key.into()) };
    state < 0
}

#[cfg(test)]
#[path = "../tests/unit/held_keys.rs"]
mod tests;
