//! The [`MeteredProcess`] type for Linux.

use std::{fs, io, path::PathBuf, time::Duration};

use rustix::{io::Errno, param::clock_ticks_per_second};

use crate::{
    ProcessUsage,
    process_meter::process_files::{ProcessStat, parse_private_bytes, parse_stat},
};

/// A process, known by its folder in `/proc` and by when it started.
#[derive(Debug)]
pub(crate) struct MeteredProcess {
    /// The folder.
    folder: PathBuf,
    /// When the process started, in ticks. Another process that gets the same number later has another start.
    start_ticks: u64,
}

impl MeteredProcess {
    /// Finds the process with the number `process_id`.
    ///
    /// # Errors
    ///
    /// Returns an error of the kind [`NotFound`](io::ErrorKind::NotFound) when there is no such process, and the operating system's error otherwise.
    pub(crate) fn open(process_id: u32) -> io::Result<Self> {
        let mut process = Self { folder: PathBuf::from(format!("/proc/{process_id}")), start_ticks: 0 };
        let stat = process.stat()?.ok_or(io::ErrorKind::NotFound)?;
        process.start_ticks = stat.start_ticks;
        Ok(process)
    }

    /// Returns what the process uses now, or `None` when it has ended.
    ///
    /// # Errors
    ///
    /// Returns the operating system's error when it does not tell.
    pub(crate) fn read(&self) -> io::Result<Option<ProcessUsage>> {
        let Some(stat) = self.stat()?.filter(|stat| stat.start_ticks == self.start_ticks) else { return Ok(None) };
        let Some(status) = self.file("status")? else { return Ok(None) };
        let Some(private_bytes) = parse_private_bytes(&status) else {
            // The memory of a process goes a moment before the process itself.
            let is_running = self.stat()?.is_some_and(|later| later.start_ticks == self.start_ticks);
            return if is_running { Err(io::ErrorKind::InvalidData.into()) } else { Ok(None) };
        };
        let ticks_per_second = clock_ticks_per_second().max(1);
        let nanoseconds = u128::from(stat.processor_ticks) * 1_000_000_000 / u128::from(ticks_per_second);
        let processor_time = Duration::from_nanos(u64::try_from(nanoseconds).unwrap_or(u64::MAX));
        Ok(Some(ProcessUsage { private_bytes, processor_time }))
    }

    /// Reads the file `stat` of the process, or returns `None` when the process has ended.
    fn stat(&self) -> io::Result<Option<ProcessStat>> {
        let Some(contents) = self.file("stat")? else { return Ok(None) };
        let stat = parse_stat(&contents).ok_or(io::ErrorKind::InvalidData)?;
        Ok((!stat.has_ended).then_some(stat))
    }

    /// Reads the file called `name` of the process, or returns `None` when the process has gone.
    fn file(&self, name: &str) -> io::Result<Option<Vec<u8>>> {
        match fs::read(self.folder.join(name)) {
            Ok(contents) => Ok(Some(contents)),
            Err(error) if error.kind() == io::ErrorKind::NotFound || Errno::from_io_error(&error) == Some(Errno::SRCH) => Ok(None),
            Err(error) => Err(error),
        }
    }
}
