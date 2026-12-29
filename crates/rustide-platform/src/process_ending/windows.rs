//! Ending a program on Windows.

use std::{
    io,
    os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle},
};

use windows_sys::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};

use crate::process_handle::open_process;

/// The number with which the process says that it was ended, as other tools do.
const EXIT_CODE: u32 = 1;

/// Ends the process with the number `process_id` unless `is_replaced` holds.
///
/// # Errors
///
/// Returns an error of the kind [`NotFound`](io::ErrorKind::NotFound) when there is no such process any more or `is_replaced` holds, and the operating
/// system's error otherwise.
pub(crate) fn end_process(process_id: u32, is_replaced: &dyn Fn() -> bool) -> io::Result<()> {
    // As long as this is open, the number is given to no other process, so that what is checked now is what is ended.
    let _held = open_process(process_id)?;
    if is_replaced() {
        return Err(io::ErrorKind::NotFound.into());
    }
    let process = open_to_end(process_id)?;
    terminate(&process)
}

/// Opens the process with the number `process_id` so that it can be ended.
#[expect(unsafe_code, reason = "opening a process is a call into kernel32, which Rust can only make as unsafe code")]
fn open_to_end(process_id: u32) -> io::Result<OwnedHandle> {
    // SAFETY: The call takes only numbers and touches no memory of ours.
    let process = unsafe { OpenProcess(PROCESS_TERMINATE, 0, process_id) };
    if process.is_null() {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: The handle was just opened, is not null, belongs to nobody else, and is closed with CloseHandle, as `OwnedHandle` does.
    Ok(unsafe { OwnedHandle::from_raw_handle(process) })
}

/// Ends `process`.
#[expect(unsafe_code, reason = "ending a process is a call into kernel32, which Rust can only make as unsafe code")]
fn terminate(process: &OwnedHandle) -> io::Result<()> {
    // SAFETY: The handle is borrowed, so it stays open during the call, which touches no memory of ours.
    let result = unsafe { TerminateProcess(process.as_raw_handle(), EXIT_CODE) };
    if result == 0 { Err(io::Error::last_os_error()) } else { Ok(()) }
}
