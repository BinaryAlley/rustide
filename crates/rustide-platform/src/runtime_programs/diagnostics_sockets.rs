//! The sockets at which .NET runtimes listen on Linux and macOS.

use std::{
    collections::BTreeSet,
    fs::{self, Metadata},
    io,
    os::unix::fs::{FileTypeExt as _, MetadataExt as _},
    path::Path,
};

use rustix::process::geteuid;

use crate::runtime_programs::diagnostics_name::process_of_socket;

/// Returns the processes that the sockets of .NET runtimes in `folder` are called after, each with the number that tells it from others that had the same.
/// Everybody can write to the usual folder, so only real sockets of this user count, and no links to one.
///
/// # Errors
///
/// Returns the error of the operating system when the folder cannot be read. A missing one has no sockets.
pub(crate) fn listening_processes(folder: &Path) -> io::Result<BTreeSet<(u32, u64)>> {
    let entries = match fs::read_dir(folder) {
        Ok(entries) => entries,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
        Err(error) => return Err(error),
    };
    let user = geteuid().as_raw();
    let processes = entries.flatten().filter_map(|entry| {
        let process = process_of_socket(entry.file_name().to_str()?)?;
        // This looks at the entry itself, not at where a link leads. A socket that goes meanwhile is no failure.
        let metadata = entry.metadata().ok()?;
        is_socket_of(&metadata, user).then_some(process)
    });
    Ok(processes.collect())
}

/// Returns whether `metadata` is that of a socket which belongs to `user`.
pub(crate) fn is_socket_of(metadata: &Metadata, user: u32) -> bool {
    metadata.file_type().is_socket() && metadata.uid() == user
}

#[cfg(test)]
#[path = "../../tests/unit/runtime_programs/diagnostics_sockets.rs"]
mod tests;
