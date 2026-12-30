//! Files and folders on the clipboard of the desktop, so that the file manager can paste what was copied here and the other way round (FILEOP-120).
//!
//! Everything but [`clipboard_mark`] can wait for other programs, so it belongs on a background thread. No test calls any of it: the clipboard belongs to
//! whoever sits at the computer. What is written and read is in [`crate::file_list_forms`], which is tested without one.

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

use std::io;

#[cfg(target_os = "linux")]
use linux as system;
#[cfg(target_os = "macos")]
use macos as system;
#[cfg(windows)]
use windows as system;

use crate::{ClipboardMark, CopiedFiles};

/// Puts `files` on the clipboard instead of what is there. Returns the mark that the clipboard has from then on. On Linux they are there only while this
/// program runs.
///
/// # Errors
///
/// Returns why the clipboard did not take them, such as that another program has it open at the moment.
pub fn put_files_on_clipboard(files: &CopiedFiles) -> io::Result<ClipboardMark> {
    system::put(files)
}

/// Returns the files on the clipboard, or `None` when it holds something else or nothing. On macOS only files that this program has cut count as cut, since
/// there the system itself has no such thing.
///
/// # Errors
///
/// Returns why the clipboard could not be read, such as that another program has it open at the moment or does not answer.
pub fn files_on_clipboard() -> io::Result<Option<CopiedFiles>> {
    system::files()
}

/// Returns the mark of what the clipboard holds now. This is quick. On Linux it tells only whether what this program has put there last is still there.
pub fn clipboard_mark() -> ClipboardMark {
    system::mark()
}

/// Empties the clipboard if it still has the mark `mark`.
///
/// # Errors
///
/// Returns why it could not be emptied.
pub fn empty_clipboard(mark: ClipboardMark) -> io::Result<()> {
    system::empty(mark)
}
