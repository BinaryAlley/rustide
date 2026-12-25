//! The function [`runtime_programs`].

use std::io;

#[cfg(unix)]
pub(crate) use system::{parent_of, start_of};

use crate::RuntimeProgram;
#[cfg(target_os = "linux")]
use crate::runtime_programs::linux as system;
#[cfg(target_os = "macos")]
use crate::runtime_programs::macos as system;
#[cfg(windows)]
use crate::runtime_programs::windows as system;

pub(crate) mod diagnostics_name;
#[cfg(unix)]
pub(crate) mod diagnostics_sockets;
#[cfg(target_os = "linux")]
pub(crate) mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
pub(crate) mod windows;

/// Returns the running .NET programs of this user, in the order of their numbers. This blocks, so it belongs on a background thread.
///
/// A program is one of .NET when its runtime listens for diagnostics, which this sees without connecting to it. So these are missing: programs of other users,
/// those whose diagnostics are switched off, those of .NET Framework, and on Linux and macOS those with another folder for temporary files. The number of a
/// program that has ended is never told as that of the process which has it now.
///
/// Any program of the user can pretend to be one of .NET, and on Windows any program can do so for a process of the user. So what
/// [`LocalConnection`](crate::LocalConnection) then reads from it is not to be believed.
///
/// # Errors
///
/// Returns the error of the operating system when it does not tell who listens.
pub fn runtime_programs() -> io::Result<Vec<RuntimeProgram>> {
    system::programs()
}
