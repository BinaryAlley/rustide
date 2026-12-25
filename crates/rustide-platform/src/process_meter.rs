//! The [`ProcessMeter`] type.

use std::io;

use crate::ProcessUsage;
#[cfg(target_os = "linux")]
use crate::process_meter::linux::MeteredProcess;
#[cfg(target_os = "macos")]
use crate::process_meter::macos::MeteredProcess;
#[cfg(windows)]
use crate::process_meter::windows::MeteredProcess;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(any(target_os = "linux", test))]
pub(crate) mod process_files;
#[cfg(windows)]
mod windows;

/// Measures how much memory and processor time one process uses, without slowing it down.
///
/// It stays with the process it was opened for: when that has ended and its number was given to another process, the meter says that the process has ended.
#[derive(Debug)]
pub struct ProcessMeter {
    /// The process, as the operating system lets it be asked.
    process: MeteredProcess,
}

impl ProcessMeter {
    /// Opens a meter for the running process with the number `process_id`.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`NotFound`](io::ErrorKind::NotFound) when there is no such process, and the operating system's error when it does not let
    /// the process be measured, for example because it belongs to another user.
    pub fn open(process_id: u32) -> io::Result<Self> {
        MeteredProcess::open(process_id).map(|process| Self { process })
    }

    /// Returns what the process uses now, or `None` when it has ended.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it does not tell.
    pub fn read(&self) -> io::Result<Option<ProcessUsage>> {
        self.process.read()
    }
}
