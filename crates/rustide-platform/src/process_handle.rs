//! Processes on Windows that are held open, and their times.

use std::{
    io,
    os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle},
    time::Duration,
};

use windows_sys::Win32::{
    Foundation::{ERROR_INVALID_PARAMETER, FILETIME},
    System::Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE},
};

/// How many nanoseconds one unit of a time of Windows is.
const NANOSECONDS_PER_UNIT: u64 = 100;

/// The times of a process.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct ProcessTimes {
    /// When the process started, counted from the beginning of 1601.
    pub(crate) created: Duration,
    /// How long its threads have run on processors.
    pub(crate) on_processors: Duration,
}

impl ProcessTimes {
    /// Returns the times of `process`.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it does not tell.
    #[expect(unsafe_code, reason = "reading the times of a process is a call into kernel32, which Rust can only make as unsafe code")]
    pub(crate) fn of(process: &OwnedHandle) -> io::Result<Self> {
        let (mut created, mut ended, mut in_system, mut in_program) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        // SAFETY: The handle is borrowed, so it stays open during the call, and the four times are valid and writable.
        let result = unsafe { GetProcessTimes(process.as_raw_handle(), &raw mut created, &raw mut ended, &raw mut in_system, &raw mut in_program) };
        if result == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(Self { created: duration_of(created), on_processors: duration_of(in_system).saturating_add(duration_of(in_program)) })
    }
}

/// Opens the process with the number `process_id`, so that it can be asked and its number is not given to another one.
///
/// # Errors
///
/// Returns an error of the kind [`NotFound`](io::ErrorKind::NotFound) when there is no such process, and the operating system's error otherwise.
#[expect(unsafe_code, reason = "opening a process is a call into kernel32, which Rust can only make as unsafe code")]
pub(crate) fn open_process(process_id: u32) -> io::Result<OwnedHandle> {
    // SAFETY: The call takes only numbers and touches no memory of ours.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, 0, process_id) };
    if process.is_null() {
        let error = io::Error::last_os_error();
        // Windows says this for a number that no process has.
        let is_missing = error.raw_os_error().and_then(|code| u32::try_from(code).ok()) == Some(ERROR_INVALID_PARAMETER);
        return Err(if is_missing { io::ErrorKind::NotFound.into() } else { error });
    }
    // SAFETY: The handle was just opened, is not null, belongs to nobody else, and is closed with CloseHandle, as `OwnedHandle` does.
    Ok(unsafe { OwnedHandle::from_raw_handle(process) })
}

/// Returns the length of time that `time` stands for.
fn duration_of(time: FILETIME) -> Duration {
    let units = (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    Duration::from_nanos_u128(u128::from(units) * u128::from(NANOSECONDS_PER_UNIT))
}
