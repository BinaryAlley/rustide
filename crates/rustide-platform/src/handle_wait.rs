//! The function [`wait_for_handle`].

use std::{
    io,
    os::windows::io::{AsRawHandle as _, BorrowedHandle},
};

use windows_sys::Win32::{
    Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::Threading::WaitForSingleObject,
};

/// Waits until `handle` is signaled, at most for `milliseconds`, and returns whether it is. A program is signaled once it has ended, and an event once it is
/// set.
///
/// # Errors
///
/// Returns the operating system's error when it cannot wait.
#[expect(unsafe_code, reason = "waiting for a program or an event is a call into kernel32, which Rust can only make as unsafe code")]
pub(crate) fn wait_for_handle(handle: BorrowedHandle<'_>, milliseconds: u32) -> io::Result<bool> {
    // SAFETY: The handle is borrowed, so it stays open during the call, which touches no memory of ours.
    let result = unsafe { WaitForSingleObject(handle.as_raw_handle(), milliseconds) };
    match result {
        WAIT_OBJECT_0 => Ok(true),
        WAIT_TIMEOUT => Ok(false),
        _ => Err(io::Error::last_os_error()),
    }
}
