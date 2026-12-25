//! The running .NET programs on macOS.

use std::{
    ffi::OsStr,
    io,
    mem::MaybeUninit,
    os::unix::ffi::OsStrExt as _,
    path::Path,
    time::{Duration, SystemTime},
};

use libc::{PROC_PIDPATHINFO_MAXSIZE, PROC_PIDTBSDINFO, SZOMB, c_int, proc_bsdinfo, proc_pidinfo, proc_pidpath};
use rustix::process::geteuid;

use crate::{
    RuntimeProgram, runtime_diagnostics_path::diagnostics_folder, runtime_program::shown_name, runtime_programs::diagnostics_sockets::listening_processes,
};

/// Returns the running .NET programs of this user, as [`runtime_programs`](crate::runtime_programs) describes.
///
/// # Errors
///
/// Returns the error of the operating system when it does not list the sockets.
pub(crate) fn programs() -> io::Result<Vec<RuntimeProgram>> {
    Ok(listening_processes(&diagnostics_folder())?.into_iter().filter_map(program_of).collect())
}

/// Returns the program with the number `process_id` that started in the second `start_second` since 1970, or `None` when it does not run any more or belongs to
/// somebody else.
fn program_of((process_id, start_second): (u32, u64)) -> Option<RuntimeProgram> {
    let number = c_int::try_from(process_id).ok()?;
    let path = path_of(number)?;
    // The process was there when its socket was listed. When it is there now, what was read in between is about it and not about another one with its number.
    let process = process_of(number)?;
    if process.pbi_status == SZOMB || process.pbi_uid != geteuid().as_raw() || process.pbi_start_tvsec != start_second {
        return None;
    }
    let since_1970 = Duration::from_secs(process.pbi_start_tvsec).checked_add(Duration::from_micros(process.pbi_start_tvusec))?;
    let name = shown_name(Path::new(OsStr::from_bytes(&path)).file_name()?);
    Some(RuntimeProgram { process_id, name, start: SystemTime::UNIX_EPOCH.checked_add(since_1970)? })
}

/// Returns the second since 1970 in which the process with the number `process_id` started, or `None` when it does not run.
pub(crate) fn start_of(process_id: u32) -> Option<u64> {
    let process = process_of(c_int::try_from(process_id).ok()?)?;
    (process.pbi_status != SZOMB).then_some(process.pbi_start_tvsec)
}

/// Returns the number of the process that has started the one with the number `process_id`, or of the one that has taken it over since, or `None` when it does
/// not run.
pub(crate) fn parent_of(process_id: u32) -> Option<u32> {
    let process = process_of(c_int::try_from(process_id).ok()?)?;
    (process.pbi_status != SZOMB).then_some(process.pbi_ppid)
}

/// Returns the path of the program that the process with the number `process_id` runs, or `None` when the system does not tell.
#[expect(unsafe_code, reason = "asking for the program of a process is a call into libproc, which Rust can only make as unsafe code")]
fn path_of(process_id: c_int) -> Option<Vec<u8>> {
    let size = u32::try_from(PROC_PIDPATHINFO_MAXSIZE).ok()?;
    let mut path = vec![0_u8; usize::try_from(size).ok()?];
    // SAFETY: `path` is writable for `size` bytes.
    let length = unsafe { proc_pidpath(process_id, path.as_mut_ptr().cast(), size) };
    path.truncate(usize::try_from(length).ok().filter(|count| *count > 0)?);
    Some(path)
}

/// Returns what the system tells about the process with the number `process_id`, or `None` when it tells nothing.
#[expect(unsafe_code, reason = "asking about a process is a call into libproc, which Rust can only make as unsafe code")]
fn process_of(process_id: c_int) -> Option<proc_bsdinfo> {
    let size = c_int::try_from(size_of::<proc_bsdinfo>()).ok()?;
    let mut process = MaybeUninit::<proc_bsdinfo>::zeroed();
    // SAFETY: The buffer is valid and writable for the struct that belongs to what is asked for, and `size` is its size.
    let length = unsafe { proc_pidinfo(process_id, PROC_PIDTBSDINFO, 0, process.as_mut_ptr().cast(), size) };
    if length != size {
        return None;
    }
    // SAFETY: The struct has only numbers, for which zeros are valid too, and the call has filled it.
    Some(unsafe { process.assume_init() })
}
