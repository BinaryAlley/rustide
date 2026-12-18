//! Starting background processes without showing them to the user.

use std::process::Command;

/// Makes `command` start without a console window of its own. On Windows a console program started from a windowed
/// program would otherwise flash a console window; elsewhere this changes nothing.
#[cfg(windows)]
pub fn hide_console_window(command: &mut Command) {
    hide_console_window_with_flags(command, 0);
}

/// Makes `command` start without a console window of its own. On Windows a console program started from a windowed
/// program would otherwise flash a console window; elsewhere this changes nothing.
#[cfg(not(windows))]
pub const fn hide_console_window(_command: &mut Command) {}

/// Makes `command` start without a console window of its own and with the process creation flags `other_flags`. A command keeps only the flags that were set
/// last, so they all have to be set together.
#[cfg(windows)]
pub(crate) fn hide_console_window_with_flags(command: &mut Command, other_flags: u32) {
    use std::os::windows::process::CommandExt as _;

    use windows_sys::Win32::System::Threading::CREATE_NO_WINDOW;

    command.creation_flags(CREATE_NO_WINDOW | other_flags);
}
