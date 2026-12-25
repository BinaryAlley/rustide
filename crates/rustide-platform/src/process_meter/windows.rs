//! The [`MeteredProcess`] type for Windows.

use std::{
    io,
    os::windows::io::{AsHandle as _, AsRawHandle as _, OwnedHandle},
};

use windows_sys::Win32::System::ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX};

use crate::{
    ProcessUsage,
    handle_wait::wait_for_handle,
    process_handle::{ProcessTimes, open_process},
};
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
    pub(crate) fn open(process_id: u32) -> io::Result<Self> {
        open_process(process_id).map(|process| Self { process })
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
        Ok(Some(ProcessUsage { private_bytes: self.private_bytes()?, processor_time: ProcessTimes::of(&self.process)?.on_processors }))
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
}
