//! The [`MeteredProcess`] type for Windows.

use std::{
    io,
    os::windows::io::{AsHandle as _, AsRawHandle as _, FromRawHandle as _, OwnedHandle},
    time::Duration,
};

use windows_sys::Win32::{
    Foundation::{ERROR_INVALID_PARAMETER, FILETIME},
    System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX},
        Threading::{GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE},
    },
};

use crate::{ProcessUsage, handle_wait::wait_for_handle};

/// How many nanoseconds one unit of a time of Windows is.
const NANOSECONDS_PER_UNIT: u64 = 100;

/// A process that is held open, so that its number is not given to another one.
#[derive(Debug)]
pub(crate) struct MeteredProcess {
    /// The process.
    process: OwnedHandle,
}

impl MeteredProcess {
    /// Opens the process with the number `process_id`.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`NotFound`](io::ErrorKind::NotFound) when there is no such process, and the operating system's error otherwise.
    #[expect(unsafe_code, reason = "opening a process is a call into kernel32, which Rust can only make as unsafe code")]
    pub(crate) fn open(process_id: u32) -> io::Result<Self> {
        // SAFETY: The call takes only numbers and touches no memory of ours.
        let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, 0, process_id) };
        if process.is_null() {
            let error = io::Error::last_os_error();
            // Windows says this for a number that no process has.
            let is_missing = error.raw_os_error().and_then(|code| u32::try_from(code).ok()) == Some(ERROR_INVALID_PARAMETER);
            return Err(if is_missing { io::ErrorKind::NotFound.into() } else { error });
        }
        // SAFETY: The handle was just opened, is not null, belongs to nobody else, and is closed with CloseHandle, as `OwnedHandle` does.
        Ok(Self { process: unsafe { OwnedHandle::from_raw_handle(process) } })
    }

    /// Returns what the process uses now, or `None` when it has ended.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it does not tell.
    pub(crate) fn read(&self) -> io::Result<Option<ProcessUsage>> {
        // A process that has ended still answers as long as it is held open.
        if wait_for_handle(self.process.as_handle(), 0)? {
            return Ok(None);
        }
        Ok(Some(ProcessUsage { private_bytes: self.private_bytes()?, processor_time: self.processor_time()? }))
    }

    /// Returns the private commit charge of the process.
    #[expect(unsafe_code, reason = "reading the memory counters of a process is a call into psapi, which Rust can only make as unsafe code")]
    fn private_bytes(&self) -> io::Result<u64> {
        let size = u32::try_from(size_of::<PROCESS_MEMORY_COUNTERS_EX>()).map_err(io::Error::other)?;
        let mut counters = PROCESS_MEMORY_COUNTERS_EX { cb: size, ..Default::default() };
        // SAFETY: `self` owns the handle, so it stays open during the call. The function takes the longer struct in the place of the shorter one and is told
        // its size, and `counters` is valid and writable for that many bytes.
        let result = unsafe { GetProcessMemoryInfo(self.process.as_raw_handle(), (&raw mut counters).cast(), size) };
        if result == 0 {
            return Err(io::Error::last_os_error());
        }
        u64::try_from(counters.PrivateUsage).map_err(io::Error::other)
    }

    /// Returns how long the threads of the process have run on processors.
    #[expect(unsafe_code, reason = "reading the times of a process is a call into kernel32, which Rust can only make as unsafe code")]
    fn processor_time(&self) -> io::Result<Duration> {
        let (mut created, mut ended, mut in_system, mut in_program) = (FILETIME::default(), FILETIME::default(), FILETIME::default(), FILETIME::default());
        // SAFETY: `self` owns the handle, so it stays open during the call, and the four times are valid and writable.
        let result = unsafe { GetProcessTimes(self.process.as_raw_handle(), &raw mut created, &raw mut ended, &raw mut in_system, &raw mut in_program) };
        if result == 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(duration_of(in_system).saturating_add(duration_of(in_program)))
    }
}

/// Returns the length of time that `time` stands for.
fn duration_of(time: FILETIME) -> Duration {
    let units = (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    Duration::from_nanos(units.saturating_mul(NANOSECONDS_PER_UNIT))
}
