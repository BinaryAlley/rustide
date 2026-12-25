//! The running .NET programs on Linux.

use std::{
    ffi::OsStr,
    fs, io,
    os::unix::{ffi::OsStrExt as _, fs::MetadataExt as _},
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use rustix::{param::clock_ticks_per_second, process::geteuid};

use crate::{
    RuntimeProgram,
    process_meter::process_files::{parse_boot_time, parse_stat},
    runtime_diagnostics_path::diagnostics_folder,
    runtime_program::shown_name,
    runtime_programs::diagnostics_sockets::listening_processes,
};

/// What the system writes behind the path of a program whose file is gone.
const DELETED: &[u8] = b" (deleted)";

/// Returns the running .NET programs of this user, as [`runtime_programs`](crate::runtime_programs) describes.
///
/// # Errors
///
/// Returns the error of the operating system when it does not list the sockets or does not tell when it started.
pub(crate) fn programs() -> io::Result<Vec<RuntimeProgram>> {
    programs_in(&diagnostics_folder())
}

/// Returns the running .NET programs of this user whose sockets are in `folder`.
///
/// # Errors
///
/// Returns the error of the operating system when it does not list the sockets or does not tell when it started.
pub(crate) fn programs_in(folder: &Path) -> io::Result<Vec<RuntimeProgram>> {
    let boot = parse_boot_time(&fs::read("/proc/stat")?).ok_or(io::ErrorKind::InvalidData)?;
    let boot = SystemTime::UNIX_EPOCH.checked_add(boot).ok_or(io::ErrorKind::InvalidData)?;
    Ok(listening_processes(folder)?.into_iter().filter_map(|process| program_of(process, boot)).collect())
}

/// Returns the program with the number `process_id` that started `start_ticks` after the system, which did at `boot`, or `None` when it does not run any more
/// or belongs to somebody else.
fn program_of((process_id, start_ticks): (u32, u64), boot: SystemTime) -> Option<RuntimeProgram> {
    let folder = PathBuf::from(format!("/proc/{process_id}"));
    if fs::metadata(&folder).ok()?.uid() != geteuid().as_raw() {
        return None;
    }
    let path = fs::read_link(folder.join("exe")).ok();
    // The process was there when its socket was listed. When it is there now, what was read in between is about it and not about another one with its number.
    parse_stat(&fs::read(folder.join("stat")).ok()?).filter(|known| !known.has_ended && known.start_ticks == start_ticks)?;
    let nanoseconds = u128::from(start_ticks) * 1_000_000_000 / u128::from(clock_ticks_per_second().max(1));
    let start = boot.checked_add(Duration::from_nanos(u64::try_from(nanoseconds).ok()?))?;
    let name = shown_name(name_of(&path?)?);
    Some(RuntimeProgram { process_id, name, start })
}

/// Returns when the process with the number `process_id` started, in ticks since the start of the system, or `None` when it does not run.
pub(crate) fn start_of(process_id: u32) -> Option<u64> {
    let stat = parse_stat(&fs::read(format!("/proc/{process_id}/stat")).ok()?)?;
    (!stat.has_ended).then_some(stat.start_ticks)
}

/// Returns the number of the process that has started the one with the number `process_id`, or of the one that has taken it over since, or `None` when it does
/// not run.
pub(crate) fn parent_of(process_id: u32) -> Option<u32> {
    let stat = parse_stat(&fs::read(format!("/proc/{process_id}/stat")).ok()?)?;
    (!stat.has_ended).then_some(stat.parent)
}

/// Returns the name of the program's file at `path`, as `/proc/<number>/exe` gives it.
pub(crate) fn name_of(path: &Path) -> Option<&OsStr> {
    let name = path.file_name()?.as_bytes();
    Some(OsStr::from_bytes(name.strip_suffix(DELETED).unwrap_or(name)))
}

#[cfg(test)]
#[path = "../../tests/unit/runtime_programs/linux.rs"]
mod tests;
