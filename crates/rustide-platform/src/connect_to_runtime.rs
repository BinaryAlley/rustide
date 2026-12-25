//! The function [`connect_to_runtime`].

use std::io;

use crate::{LocalConnection, runtime_diagnostics_path};

/// Connects to the .NET runtime of the process with the number `process_id`, where it listens for diagnostics. Never waits.
///
/// Any program can listen in the place of a runtime, so this only connects to where the process itself does. What it sends is still not to be believed.
///
/// # Errors
///
/// Returns an error of the kind [`NotFound`](io::ErrorKind::NotFound) when nobody listens, on Windows [`PermissionDenied`](io::ErrorKind::PermissionDenied) when
/// another process does, and otherwise the operating system's error.
pub fn connect_to_runtime(process_id: u32) -> io::Result<LocalConnection> {
    let path = runtime_diagnostics_path(process_id).ok_or(io::ErrorKind::NotFound)?;
    let connection = LocalConnection::open(&path)?;
    #[cfg(windows)]
    if connection.server_process_id()? != process_id {
        return Err(io::ErrorKind::PermissionDenied.into());
    }
    Ok(connection)
}
