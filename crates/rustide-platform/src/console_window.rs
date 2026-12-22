//! Starting programs in a console window of their own.

use std::{
    fs::{File, OpenOptions},
    io,
    process::Command,
};

/// The name under which a process opens the input of its console.
#[cfg(windows)]
const CONSOLE_INPUT: &str = "CONIN$";

/// The name under which a process opens the output of its console.
#[cfg(windows)]
const CONSOLE_OUTPUT: &str = "CONOUT$";

/// The name under which a process opens the input of its terminal.
#[cfg(not(windows))]
const CONSOLE_INPUT: &str = "/dev/tty";

/// The name under which a process opens the output of its terminal.
#[cfg(not(windows))]
const CONSOLE_OUTPUT: &str = "/dev/tty";

/// Opens the console that this process is in, and returns its input and its output, whatever the standard streams of the process are.
///
/// # Errors
///
/// Returns the error of the operating system when the process has no console.
pub fn open_console() -> io::Result<(File, File)> {
    let input = OpenOptions::new().read(true).write(true).open(CONSOLE_INPUT)?;
    let output = OpenOptions::new().read(true).write(true).open(CONSOLE_OUTPUT)?;
    Ok((input, output))
}

/// Returns whether this system has one way to give a program a console window of its own, so that [`show_console_window`] does something. It has on
/// Windows; Linux and macOS have many terminal programs and no call that opens one.
pub const fn can_show_console_window() -> bool {
    cfg!(windows)
}

/// Makes `command` start in a new console window of its own, which the user sees and types into, instead of in the console of the program that starts it
/// or in none. Where [`can_show_console_window`] says that there is no such window, this changes nothing.
#[cfg(windows)]
pub fn show_console_window(command: &mut Command) {
    use std::os::windows::process::CommandExt as _;

    use windows_sys::Win32::System::Threading::CREATE_NEW_CONSOLE;

    command.creation_flags(CREATE_NEW_CONSOLE);
}

/// Makes `command` start in a new console window of its own, which the user sees and types into, instead of in the console of the program that starts it
/// or in none. Where [`can_show_console_window`] says that there is no such window, this changes nothing.
#[cfg(not(windows))]
pub const fn show_console_window(_command: &mut Command) {}
