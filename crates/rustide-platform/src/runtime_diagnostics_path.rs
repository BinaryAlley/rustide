//! The function [`runtime_diagnostics_path`].

use std::path::PathBuf;
#[cfg(unix)]
use std::{fs, path::Path};

#[cfg(unix)]
use crate::runtime_programs::{diagnostics_sockets::is_socket_of, start_of};

/// Returns where the .NET runtime of the process with the number `process_id` listens for diagnostics, as the documentation of its diagnostics protocol names
/// it, or `None` when it does not listen. A [`LocalConnection`](crate::LocalConnection) can be opened to it.
///
/// On Windows that is a named pipe whose name follows from the number, so it is returned also when nothing listens there.
#[cfg(windows)]
#[expect(clippy::unnecessary_wraps, reason = "the function of the other platforms does not always find a place")]
pub fn runtime_diagnostics_path(process_id: u32) -> Option<PathBuf> {
    Some(PathBuf::from(format!(r"\\.\pipe\dotnet-diagnostic-{process_id}")))
}

/// Returns where the .NET runtime of the process with the number `process_id` listens for diagnostics, as the documentation of its diagnostics protocol names
/// it, or `None` when it does not listen. A [`LocalConnection`](crate::LocalConnection) can be opened to it.
///
/// Elsewhere than on Windows that is a socket in the temporary folder, to which everybody can write. So only a real socket of this user counts that is called
/// after the start of this very process.
#[cfg(unix)]
pub fn runtime_diagnostics_path(process_id: u32) -> Option<PathBuf> {
    use rustix::process::geteuid;

    socket_in(&diagnostics_folder(), (process_id, start_of(process_id)?), geteuid().as_raw())
}

/// Returns the folder in which .NET runtimes put their diagnostics sockets, as the documentation of the diagnostics protocol names it.
#[cfg(unix)]
pub(crate) fn diagnostics_folder() -> PathBuf {
    use std::env;

    env::var_os("TMPDIR").filter(|folder| !folder.is_empty()).map_or_else(|| PathBuf::from("/tmp"), PathBuf::from)
}

/// Returns the socket in `folder` of the process with this number and start, or `None` when there is none that belongs to `user` and is no link. The start is
/// counted as in the names of the sockets: in ticks since the start of the system on Linux and in seconds since 1970 on macOS.
#[cfg(unix)]
pub(crate) fn socket_in(folder: &Path, (process_id, start): (u32, u64), user: u32) -> Option<PathBuf> {
    let path = folder.join(format!("dotnet-diagnostic-{process_id}-{start}-socket"));
    // This looks at the entry itself, not at where a link leads.
    let metadata = fs::symlink_metadata(&path).ok()?;
    is_socket_of(&metadata, user).then_some(path)
}

#[cfg(test)]
#[path = "../tests/unit/runtime_diagnostics_path.rs"]
mod tests;
