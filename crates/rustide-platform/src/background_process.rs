//! Starting background processes without showing them to the user.

use std::process::Command;

/// Makes `command` start without a console window of its own. On Windows a console program started from a windowed
/// program would otherwise flash a console window; elsewhere this changes nothing.
#[cfg(windows)]
pub fn hide_console_window(command: &mut Command) {
    use std::os::windows::process::CommandExt;

    /// The process creation flag that starts a console program without a console window.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

/// Makes `command` start without a console window of its own. On Windows a console program started from a windowed
/// program would otherwise flash a console window; elsewhere this changes nothing.
#[cfg(not(windows))]
pub const fn hide_console_window(_command: &mut Command) {}
