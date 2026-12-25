//! The function [`runtime_diagnostics_path`].

use std::path::PathBuf;
#[cfg(any(unix, test))]
use std::{fs, path::Path};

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
/// Elsewhere than on Windows that is a socket in the temporary folder, which this looks through.
#[cfg(unix)]
pub fn runtime_diagnostics_path(process_id: u32) -> Option<PathBuf> {
    newest_socket(&diagnostics_folder(), process_id)
}

/// Returns the folder in which .NET runtimes put their diagnostics sockets, as the documentation of the diagnostics protocol names it.
#[cfg(unix)]
pub(crate) fn diagnostics_folder() -> PathBuf {
    use std::env;

    env::var_os("TMPDIR").filter(|folder| !folder.is_empty()).map_or_else(|| PathBuf::from("/tmp"), PathBuf::from)
}
/// Returns the newest diagnostics socket in `folder` for the process with the number `process_id`. An older one was left by a process that had the same number
/// and did not end by itself.
#[cfg(any(unix, test))]
pub(crate) fn newest_socket(folder: &Path, process_id: u32) -> Option<PathBuf> {
    let beginning = format!("dotnet-diagnostic-{process_id}-");
    let sockets = fs::read_dir(folder).ok()?.flatten().filter(|entry| {
        let name = entry.file_name();
        name.to_str().is_some_and(|name| name.starts_with(&beginning) && name.ends_with("-socket"))
    });
    sockets.max_by_key(|entry| entry.metadata().and_then(|metadata| metadata.modified()).ok()).map(|entry| entry.path())
}

#[cfg(test)]
#[path = "../tests/unit/runtime_diagnostics_path.rs"]
mod tests;
