//! The console of this process on Linux and macOS, where [`OwnConsole`](crate::OwnConsole) does not work.

use std::io;

/// Refuses. Each function here returns this.
fn unsupported<T>() -> io::Result<T> {
    Err(io::ErrorKind::Unsupported.into())
}

/// Does not take the console.
pub(crate) fn ignore_breaks() -> io::Result<()> {
    unsupported()
}

/// Does not change the title.
pub(crate) fn set_title(_title: &str) -> io::Result<()> {
    unsupported()
}

/// Does not read the console.
pub(crate) fn visible_lines() -> io::Result<Vec<String>> {
    unsupported()
}

/// Does not write to the console.
pub(crate) fn ask(_text: &str) -> io::Result<()> {
    unsupported()
}

/// Does not wait.
pub(crate) fn wait_for_enter() -> io::Result<()> {
    unsupported()
}
