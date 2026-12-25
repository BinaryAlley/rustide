//! The running .NET programs on Windows.
//!
//! Each runtime listens at a named pipe that is called after the number of its process, and all pipes are entries of one folder of the system.

use std::{
    collections::BTreeSet,
    ffi::OsString,
    fs, io,
    os::windows::{
        ffi::OsStringExt as _,
        io::{AsHandle as _, AsRawHandle as _, FromRawHandle as _, OwnedHandle},
    },
    path::PathBuf,
    process, ptr, slice,
    time::{Duration, SystemTime},
};

use windows_sys::Win32::{
    Security::{GetLengthSid, GetTokenInformation, TOKEN_QUERY, TOKEN_USER, TokenUser},
    System::Threading::{OpenProcessToken, PROCESS_NAME_WIN32, QueryFullProcessImageNameW},
};

use crate::{
    RuntimeProgram,
    handle_wait::wait_for_handle,
    process_handle::{ProcessTimes, open_process},
    runtime_program::shown_name,
    runtime_programs::diagnostics_name::process_of_pipe,
};

/// The folder with the names of all named pipes.
const PIPE_FOLDER: &str = r"\\.\pipe\";

/// How many UTF-16 units the longest path has, with the zero behind it.
const LONGEST_PATH: usize = 32_768;

/// The time from the beginning of 1601, where Windows counts from, to that of 1970.
const FROM_1601_TO_1970: Duration = Duration::from_hours(3_234_576);

/// How many parts of 8 bytes hold the user of a process: 16 bytes for a pointer and flags, and at most 68 for the number of the user it points to.
const USER_PARTS: usize = 11;

/// Returns the running .NET programs of this user, as [`runtime_programs`](crate::runtime_programs) describes.
///
/// # Errors
///
/// Returns the error of the operating system when it does not list the pipes or does not tell who the user is.
pub(crate) fn programs() -> io::Result<Vec<RuntimeProgram>> {
    let user = user_of(&open_process(process::id())?)?;
    let mut held: Vec<(OwnedHandle, RuntimeProgram)> = listening_processes()?.into_iter().filter_map(|process_id| program_of(process_id, &user)).collect();
    // A process that is held open keeps its number. So a pipe that is still there now is not one of an earlier process with the same number.
    let still_listening = listening_processes()?;
    held.retain(|(_, program)| still_listening.contains(&program.process_id));
    Ok(held.into_iter().map(|(_, program)| program).collect())
}

/// Returns the numbers of all processes that a pipe of a .NET runtime is called after.
fn listening_processes() -> io::Result<BTreeSet<u32>> {
    let entries = fs::read_dir(PIPE_FOLDER)?;
    // A pipe that goes while the folder is read is no failure.
    Ok(entries.flatten().filter_map(|entry| process_of_pipe(entry.file_name().to_str()?)).collect())
}

/// Returns the program with the number `process_id`, held open, or `None` when it does not run, belongs to somebody else than `user` or cannot be looked at.
fn program_of(process_id: u32, user: &[u8]) -> Option<(OwnedHandle, RuntimeProgram)> {
    let describe = || {
        let process = open_process(process_id)?;
        if wait_for_handle(process.as_handle(), 0)? || user_of(&process)? != user {
            return Ok(None);
        }
        let path = path_of(&process)?;
        let name = shown_name(path.file_name().unwrap_or(path.as_os_str()));
        let start = time_of(ProcessTimes::of(&process)?.created).ok_or(io::ErrorKind::InvalidData)?;
        Ok(Some((process, RuntimeProgram { process_id, name, start })))
    };
    // Windows does not let the processes of other users be looked at, so this is usual.
    describe().unwrap_or_else(|error: io::Error| {
        tracing::debug!(%error, process_id, "a program with a diagnostics pipe is not listed");
        None
    })
}

/// Returns the time that is `since_1601` after the beginning of 1601, or `None` when it is before 1970, which no process is.
fn time_of(since_1601: Duration) -> Option<SystemTime> {
    SystemTime::UNIX_EPOCH.checked_add(since_1601.checked_sub(FROM_1601_TO_1970)?)
}

/// Returns the path of the program that `process` runs.
#[expect(unsafe_code, reason = "asking for the program of a process is a call into kernel32, which Rust can only make as unsafe code")]
fn path_of(process: &OwnedHandle) -> io::Result<PathBuf> {
    let mut path = vec![0_u16; LONGEST_PATH];
    let mut length = u32::try_from(path.len()).map_err(io::Error::other)?;
    // SAFETY: The process is open during the call, and `path` is writable for `length` units.
    let is_done = unsafe { QueryFullProcessImageNameW(process.as_raw_handle(), PROCESS_NAME_WIN32, path.as_mut_ptr(), &raw mut length) };
    if is_done == 0 {
        return Err(io::Error::last_os_error());
    }
    path.truncate(usize::try_from(length).map_err(io::Error::other)?);
    Ok(OsString::from_wide(&path).into())
}

/// Returns the number (`SID`) of the user that `process` runs for, as Windows writes it. Two of them are the same user when their bytes are the same.
#[expect(unsafe_code, reason = "asking for the user of a process is a call into advapi32, which Rust can only make as unsafe code")]
fn user_of(process: &OwnedHandle) -> io::Result<Vec<u8>> {
    let mut token = ptr::null_mut();
    // SAFETY: The process is open during the call, and `token` is writable.
    let is_open = unsafe { OpenProcessToken(process.as_raw_handle(), TOKEN_QUERY, &raw mut token) };
    if is_open == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: The handle was just opened, belongs to nobody else, and is closed with CloseHandle, as `OwnedHandle` does.
    let token = unsafe { OwnedHandle::from_raw_handle(token) };
    let mut buffer = [0_u64; USER_PARTS];
    let size = u32::try_from(size_of_val(&buffer)).map_err(io::Error::other)?;
    let mut needed = 0;
    // SAFETY: The token is open during the call, and `buffer` is writable for `size` bytes.
    let is_done = unsafe { GetTokenInformation(token.as_raw_handle(), TokenUser, (&raw mut buffer).cast(), size, &raw mut needed) };
    if is_done == 0 {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: The call has written a `TOKEN_USER` to the beginning of `buffer`, which is longer than that and aligned to 8 bytes, as the pointer in it needs.
    let user = unsafe { (&raw const buffer).cast::<TOKEN_USER>().read() }.User.Sid;
    // SAFETY: The call has succeeded, so the pointer leads to a valid number of a user, which is in `buffer` too.
    let length = unsafe { GetLengthSid(user) };
    // SAFETY: The number has `length` bytes, all of them written by the call, and `buffer` lives and does not change until they are copied.
    let bytes = unsafe { slice::from_raw_parts(user.cast::<u8>(), usize::try_from(length).map_err(io::Error::other)?) };
    Ok(bytes.to_vec())
}

#[cfg(test)]
#[path = "../../tests/unit/runtime_programs/windows.rs"]
mod tests;
