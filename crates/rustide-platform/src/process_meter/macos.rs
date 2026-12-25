//! The [`MeteredProcess`] type for macOS.

use std::{io, mem::MaybeUninit, time::Duration};

#[expect(deprecated, reason = "the libc crate points to another crate for this call, which would be one more dependency for a single function")]
use libc::mach_timebase_info;
use libc::{ESRCH, RUSAGE_INFO_V4, c_int, proc_pid_rusage, rusage_info_v4};

use crate::ProcessUsage;

/// A process, known by its number and by when it started.
#[derive(Debug)]
pub(crate) struct MeteredProcess {
    /// The number.
    process_id: c_int,
    /// When the process started. Another process that gets the same number later has another start.
    start: u64,
    /// How many nanoseconds the system's units of time are: the first number divided by the second.
    timebase: (u32, u32),
}

impl MeteredProcess {
    /// Finds the process with the number `process_id`.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`NotFound`](io::ErrorKind::NotFound) when there is no such process, and the operating system's error otherwise.
    pub(crate) fn open(process_id: u32) -> io::Result<Self> {
        let process_id = c_int::try_from(process_id).map_err(|_| io::ErrorKind::NotFound)?;
        let start = usage_of(process_id)?.ok_or(io::ErrorKind::NotFound)?.ri_proc_start_abstime;
        Ok(Self { process_id, start, timebase: timebase()? })
    }

    /// Returns what the process uses now, or `None` when it has ended.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it does not tell.
    pub(crate) fn read(&self) -> io::Result<Option<ProcessUsage>> {
        let Some(usage) = usage_of(self.process_id)?.filter(|usage| usage.ri_proc_start_abstime == self.start) else { return Ok(None) };
        let (numerator, denominator) = self.timebase;
        let units = u128::from(usage.ri_user_time) + u128::from(usage.ri_system_time);
        let nanoseconds = units * u128::from(numerator) / u128::from(denominator.max(1));
        let processor_time = Duration::from_nanos(u64::try_from(nanoseconds).unwrap_or(u64::MAX));
        Ok(Some(ProcessUsage { private_bytes: usage.ri_phys_footprint, processor_time }))
    }
}

/// Returns what the system tells about the process with the number `process_id`, or `None` when there is none.
#[expect(unsafe_code, reason = "asking what a process uses is a call into libproc, which Rust can only make as unsafe code")]
fn usage_of(process_id: c_int) -> io::Result<Option<rusage_info_v4>> {
    let mut usage = MaybeUninit::<rusage_info_v4>::zeroed();
    // SAFETY: The buffer is valid and writable for the struct that belongs to the version named.
    let result = unsafe { proc_pid_rusage(process_id, RUSAGE_INFO_V4, usage.as_mut_ptr().cast()) };
    if result != 0 {
        let error = io::Error::last_os_error();
        return if error.raw_os_error() == Some(ESRCH) { Ok(None) } else { Err(error) };
    }
    // SAFETY: The struct has only numbers, for which zeros are valid too, and the call has filled it.
    Ok(Some(unsafe { usage.assume_init() }))
}

/// Returns how many nanoseconds the system's units of time are, as a fraction.
#[expect(unsafe_code, reason = "asking for the units of time is a call into the kernel's interface, which Rust can only make as unsafe code")]
#[expect(deprecated, reason = "the libc crate points to another crate for this call, which would be one more dependency for a single function")]
fn timebase() -> io::Result<(u32, u32)> {
    let mut timebase = mach_timebase_info { numer: 0, denom: 0 };
    // SAFETY: The struct is valid and writable during the call.
    let result = unsafe { mach_timebase_info(&raw mut timebase) };
    if result == 0 { Ok((timebase.numer, timebase.denom)) } else { Err(io::Error::other("the units of time are unknown")) }
}
