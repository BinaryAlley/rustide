//! The [`OwnConsole`] type.

use std::io;

#[cfg(unix)]
use crate::own_console::unsupported as system;
#[cfg(windows)]
use crate::own_console::windows as system;

#[cfg(unix)]
mod unsupported;
#[cfg(windows)]
mod windows;

/// The console that this process is in and that other programs join: whoever has it looks at it, says something in it, and waits for its user. Only Windows
/// has this. A process has one console at most, so there are no values of this type.
#[derive(Debug)]
pub enum OwnConsole {}

impl OwnConsole {
    /// Takes the console that this process is in. From then on Ctrl+C and Ctrl+Break do not end this process. The other programs of the console still get them.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`Unsupported`](io::ErrorKind::Unsupported) on Linux and macOS, and the operating system's error when it has no console.
    pub fn take() -> io::Result<()> {
        system::ignore_breaks()
    }

    /// Gives the console the title `title`.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it refuses.
    pub fn set_title(title: &str) -> io::Result<()> {
        system::set_title(title)
    }

    /// Returns the lines that the console shows now, from top to bottom and each in its full width. This is what its window shows, also when a program has
    /// taken another screen for itself, and not what has scrolled away.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the console cannot be read.
    pub fn visible_lines() -> io::Result<Vec<String>> {
        system::visible_lines()
    }

    /// Writes `text` behind what the console shows, for [`Self::wait_for_key`] to wait for the answer, and forgets every key that was typed before that.
    /// Whatever a program has done to the way in which the console reads and writes is undone first.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the console does not take it.
    pub fn ask(text: &str) -> io::Result<()> {
        system::ask(text)
    }

    /// Waits until the user has pressed a key in the console, after [`Self::ask`]. Ctrl+C is one, and keys that only change others are none: Shift, Ctrl, Alt,
    /// the Windows key and the locks. This blocks for as long as that takes.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when the console cannot be read.
    pub fn wait_for_key() -> io::Result<()> {
        system::wait_for_key()
    }
}
